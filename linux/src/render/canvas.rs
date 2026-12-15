use crate::mpris::{MediaChoice, Rgba};
use cosmic_text::{Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pattern, Pixmap, PixmapPaint, PixmapRef, Point, RadialGradient, Rect, SpreadMode,
    Stroke, Transform,
};

#[derive(Debug, Clone, Copy)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn inflate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x - dx,
            y: self.y - dy,
            w: self.w + dx * 2.0,
            h: self.h + dy * 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
}

#[derive(Debug, Clone, Copy)]
pub struct FontSpec {
    pub size_px: f32,
    pub bold: bool,
    pub mono: bool,
}

impl FontSpec {
    pub fn ui(pt: f32, bold: bool, scale: f32) -> Self {
        Self {
            size_px: (pt * 1.3333 * scale).max(8.0),
            bold,
            mono: false,
        }
    }

    pub fn mono(pt: f32, bold: bool, scale: f32) -> Self {
        Self {
            size_px: (pt * 1.3333 * scale).max(8.0),
            bold,
            mono: true,
        }
    }

    fn attrs(self) -> Attrs<'static> {
        let family = if self.mono {
            Family::Monospace
        } else {
            Family::SansSerif
        };
        let weight = if self.bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        };
        Attrs::new().family(family).weight(weight)
    }
}

pub struct TextEngine {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
        }
    }

    pub fn measure_width(&mut self, text: &str, font: FontSpec) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let metrics = Metrics::new(font.size_px, font.size_px * 1.3);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_wrap(&mut self.font_system, Wrap::None);
        buffer.set_size(&mut self.font_system, None, None);
        buffer.set_text(&mut self.font_system, text, font.attrs(), Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
            .layout_runs()
            .map(|r| r.line_w)
            .fold(0.0_f32, f32::max)
    }

    pub fn measure_key_badge_width(
        &mut self,
        text: &str,
        font: FontSpec,
        min_height: f32,
        scale: f32,
    ) -> f32 {
        let pad_x = 6.0 * scale;
        let w = self.measure_width(text, font);
        min_height.max(w + pad_x * 2.0)
    }
}

pub struct Canvas<'a> {
    pixmap: &'a mut Pixmap,
    text: &'a mut TextEngine,
    clip: Option<RectF>,
}

impl<'a> Canvas<'a> {
    pub fn new(pixmap: &'a mut Pixmap, text: &'a mut TextEngine) -> Self {
        Self {
            pixmap,
            text,
            clip: None,
        }
    }

    pub fn set_clip(&mut self, clip: Option<RectF>) {
        self.clip = clip;
    }

    pub fn measure_width(&mut self, text: &str, font: FontSpec) -> f32 {
        self.text.measure_width(text, font)
    }

    pub fn measure_key_badge_width(
        &mut self,
        text: &str,
        font: FontSpec,
        min_height: f32,
        scale: f32,
    ) -> f32 {
        self.text
            .measure_key_badge_width(text, font, min_height, scale)
    }

    fn build_clip_mask(&self) -> Option<Mask> {
        let clip = self.clip?;
        let mut mask = Mask::new(self.pixmap.width(), self.pixmap.height())?;
        let rect = Rect::from_xywh(clip.x, clip.y, clip.w.max(0.0), clip.h.max(0.0))?;
        let path = PathBuilder::from_rect(rect);
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        Some(mask)
    }

    pub fn fill_rect(&mut self, rect: RectF, color: Rgba) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(r) = Rect::from_xywh(rect.x, rect.y, rect.w, rect.h) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let mask = self.build_clip_mask();
        self.pixmap
            .fill_rect(r, &paint, Transform::identity(), mask.as_ref());
    }

    pub fn stroke_rect(&mut self, rect: RectF, width: f32, color: Rgba) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let Some(r) = Rect::from_xywh(
            rect.x + half,
            rect.y + half,
            (rect.w - width).max(0.5),
            (rect.h - width).max(0.5),
        ) else {
            return;
        };
        let path = PathBuilder::from_rect(r);
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn fill_rounded_rect(&mut self, rect: RectF, radius: f32, color: Rgba) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let mask = self.build_clip_mask();
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn stroke_rounded_rect(&mut self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        let inset = width * 0.5;
        let inner = RectF::new(
            rect.x + inset,
            rect.y + inset,
            (rect.w - width).max(0.5),
            (rect.h - width).max(0.5),
        );
        let Some(path) = rounded_rect_path(inner, (radius - inset).max(0.5)) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn fill_ellipse(&mut self, rect: RectF, color: Rgba) {
        let Some(path) = ellipse_path(rect) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let mask = self.build_clip_mask();
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn stroke_ellipse(&mut self, rect: RectF, width: f32, color: Rgba) {
        let inset = width * 0.5;
        let inner = RectF::new(
            rect.x + inset,
            rect.y + inset,
            (rect.w - width).max(0.5),
            (rect.h - width).max(0.5),
        );
        let Some(path) = ellipse_path(inner) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgba) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(color));
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn fill_linear_gradient_rect(
        &mut self,
        rect: RectF,
        start_color: Rgba,
        end_color: Rgba,
        diagonal: bool,
    ) {
        let Some(r) = Rect::from_xywh(rect.x, rect.y, rect.w.max(0.5), rect.h.max(0.5)) else {
            return;
        };
        let (p0, p1) = if diagonal {
            (
                Point::from_xy(rect.x, rect.y),
                Point::from_xy(rect.right(), rect.bottom()),
            )
        } else {
            (
                Point::from_xy(rect.x, rect.y),
                Point::from_xy(rect.x, rect.bottom()),
            )
        };
        let Some(shader) = LinearGradient::new(
            p0,
            p1,
            vec![
                GradientStop::new(0.0, to_skia_color(start_color)),
                GradientStop::new(1.0, to_skia_color(end_color)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap
            .fill_rect(r, &paint, Transform::identity(), mask.as_ref());
    }

    pub fn draw_ambient_glow(&mut self, area: RectF, color: Rgba, center_alpha: u8) {
        if area.w <= 1.0 || area.h <= 1.0 {
            return;
        }
        let Some(path) = ellipse_path(area) else {
            return;
        };
        let cx = area.x + area.w * 0.5;
        let cy = area.y + area.h * 0.5;
        let rx = area.w * 0.5;
        let ry = area.h * 0.5;
        let transform = Transform::from_translate(cx, cy).pre_scale(rx, ry);
        let Some(shader) = RadialGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(0.0, 0.0),
            1.0,
            vec![
                GradientStop::new(
                    0.0,
                    Color::from_rgba8(color.r, color.g, color.b, center_alpha),
                ),
                GradientStop::new(1.0, Color::from_rgba8(color.r, color.g, color.b, 0)),
            ],
            SpreadMode::Pad,
            transform,
        ) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        let mask = self.build_clip_mask();
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            mask.as_ref(),
        );
    }

    pub fn draw_cover_art(
        &mut self,
        choice: &MediaChoice,
        bounds: RectF,
        radius: f32,
        monogram_font: FontSpec,
    ) {
        if bounds.w <= 0.0 || bounds.h <= 0.0 {
            return;
        }
        let Some(clip_path) = rounded_rect_path(bounds, radius) else {
            return;
        };
        let Some(mut mask) = Mask::new(self.pixmap.width(), self.pixmap.height()) else {
            return;
        };
        mask.fill_path(&clip_path, FillRule::Winding, true, Transform::identity());
        if let Some(outer_clip) = self.clip {
            // Intersect with outer clip rect if present
            if let Some(outer_r) =
                Rect::from_xywh(outer_clip.x, outer_clip.y, outer_clip.w, outer_clip.h)
            {
                let mut outer_mask = Mask::new(self.pixmap.width(), self.pixmap.height()).unwrap();
                outer_mask.fill_path(
                    &PathBuilder::from_rect(outer_r),
                    FillRule::Winding,
                    false,
                    Transform::identity(),
                );
                let md = mask.data_mut();
                let od = outer_mask.data();
                for (m, o) in md.iter_mut().zip(od.iter()) {
                    *m = ((*m as u16 * *o as u16) / 255) as u8;
                }
            }
        }

        if let Some(thumb) = &choice.thumbnail {
            if let Some(src) =
                PixmapRef::from_bytes(&thumb.premul_rgba, thumb.width, thumb.height)
            {
                let sx = bounds.w / thumb.width as f32;
                let sy = bounds.h / thumb.height as f32;
                let transform = Transform::from_translate(bounds.x, bounds.y).pre_scale(sx, sy);
                let paint = PixmapPaint {
                    opacity: 1.0,
                    blend_mode: tiny_skia::BlendMode::SourceOver,
                    quality: FilterQuality::Bilinear,
                };
                self.pixmap.draw_pixmap(0, 0, src, &paint, transform, Some(&mask));
                return;
            }
        }

        // Fallback gradient + subtle vinyl ring + monogram
        let top_color = blend(choice.accent_color, Rgba::rgb(24, 26, 36), 0.45);
        let bot_color = blend(choice.accent_color, Rgba::rgb(12, 13, 18), 0.78);
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(bounds.x, bounds.y),
            Point::from_xy(bounds.right(), bounds.bottom()),
            vec![
                GradientStop::new(0.0, to_skia_color(top_color)),
                GradientStop::new(1.0, to_skia_color(bot_color)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Default::default()
            };
            if let Some(r) = Rect::from_xywh(bounds.x, bounds.y, bounds.w, bounds.h) {
                self.pixmap
                    .fill_rect(r, &paint, Transform::identity(), Some(&mask));
            }
        }

        let ring = bounds.w * 0.62;
        let ring_rect = RectF::new(
            bounds.x + (bounds.w - ring) * 0.5,
            bounds.y + (bounds.h - ring) * 0.5,
            ring,
            ring,
        );
        if let Some(ring_path) = ellipse_path(ring_rect) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba8(255, 255, 255, 40));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (bounds.w * 0.025).max(1.0),
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&ring_path, &paint, &stroke, Transform::identity(), Some(&mask));
        }

        let initial: String = choice
            .app_name
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "♪".to_string());
        self.draw_text_single(
            &initial,
            monogram_font,
            bounds,
            Rgba::rgba(245, 242, 235, 220),
            HAlign::Center,
            false,
        );
    }

    pub fn draw_mini_vinyl_emblem(&mut self, bounds: RectF) {
        self.fill_ellipse(bounds, Rgba::rgb(22, 23, 30));
        self.stroke_ellipse(
            bounds,
            (bounds.w * 0.06).max(1.0),
            Rgba::rgba(242, 184, 75, 170),
        );

        let cd = bounds.w * 0.44;
        let center = RectF::new(
            bounds.x + (bounds.w - cd) * 0.5,
            bounds.y + (bounds.h - cd) * 0.5,
            cd,
            cd,
        );
        self.fill_ellipse(center, Rgba::rgb(242, 184, 75));

        let bar_w = (cd * 0.18).max(1.2);
        let bar_h = cd * 0.48;
        let gap = (cd * 0.15).max(1.0);
        let cx = bounds.x + bounds.w * 0.5;
        let cy = bounds.y + bounds.h * 0.5;
        let dark = Rgba::rgb(16, 17, 22);
        self.fill_rect(
            RectF::new(cx - gap * 0.5 - bar_w, cy - bar_h * 0.5, bar_w, bar_h),
            dark,
        );
        self.fill_rect(RectF::new(cx + gap * 0.5, cy - bar_h * 0.5, bar_w, bar_h), dark);
    }

    pub fn draw_equalizer(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: Rgba,
        tick: u32,
    ) {
        let bar_w = (width * 0.23).max(2.0);
        let gap = (width - bar_w * 3.0) * 0.5;
        let phases = [0.0_f64, 2.1, 4.2];
        for (i, phase) in phases.iter().enumerate() {
            let wave = 0.32 + 0.68 * (0.5 + 0.5 * ((tick as f64) * 0.42 + phase).sin());
            let h = ((height as f64 * wave) as f32).max(bar_w);
            let bx = x + i as f32 * (bar_w + gap);
            let by = y + height - h;
            self.fill_rounded_rect(RectF::new(bx, by, bar_w, h), bar_w * 0.5, color);
        }
    }

    pub fn draw_spinner(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        track_color: Rgba,
        arc_color: Rgba,
        tick: u32,
    ) {
        let stroke_w = (radius * 0.2).max(2.0);
        let rect = RectF::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        self.stroke_ellipse(rect, stroke_w, track_color);

        let start_deg = ((tick * 24) % 360) as f32;
        let sweep_deg = 105.0_f32;
        let steps = 20;
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let deg = start_deg + sweep_deg * (i as f32 / steps as f32);
            let rad = deg * PI / 180.0;
            let px = cx + radius * rad.cos();
            let py = cy + radius * rad.sin();
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(to_skia_color(arc_color));
            paint.anti_alias = true;
            let stroke = Stroke {
                width: stroke_w,
                line_cap: LineCap::Round,
                ..Default::default()
            };
            let mask = self.build_clip_mask();
            self.pixmap.stroke_path(
                &path,
                &paint,
                &stroke,
                Transform::identity(),
                mask.as_ref(),
            );
        }
    }

    pub fn draw_key_badge(
        &mut self,
        text: &str,
        font: FontSpec,
        x: f32,
        y: f32,
        height: f32,
        bg: Rgba,
        border: Rgba,
        fg: Rgba,
        scale: f32,
    ) -> f32 {
        let w = self.measure_key_badge_width(text, font, height, scale);
        let rect = RectF::new(x, y, w, height);
        self.fill_rounded_rect(rect, 4.0 * scale, bg);
        self.stroke_rounded_rect(rect, 4.0 * scale, 1.0, border);
        self.draw_text_single(text, font, rect, fg, HAlign::Center, false);
        x + w
    }

    pub fn draw_text_single(
        &mut self,
        text: &str,
        font: FontSpec,
        rect: RectF,
        color: Rgba,
        h_align: HAlign,
        ellipsis: bool,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let display = if ellipsis {
            self.ellipsize(text, font, rect.w)
        } else {
            text.to_string()
        };

        let metrics = Metrics::new(font.size_px, font.size_px * 1.25);
        let mut buffer = Buffer::new(&mut self.text.font_system, metrics);
        buffer.set_wrap(&mut self.text.font_system, Wrap::None);
        buffer.set_size(&mut self.text.font_system, None, None);
        buffer.set_text(
            &mut self.text.font_system,
            &display,
            font.attrs(),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut self.text.font_system, false);

        let line_w = buffer
            .layout_runs()
            .next()
            .map(|r| r.line_w)
            .unwrap_or(0.0);
        let draw_x = match h_align {
            HAlign::Left => rect.x,
            HAlign::Center => rect.x + (rect.w - line_w) * 0.5,
            HAlign::Right => rect.right() - line_w,
        };
        let draw_y = rect.y + (rect.h - metrics.line_height) * 0.5;
        self.blit_text_buffer(&buffer, draw_x, draw_y, rect, color);
    }

    pub fn draw_text_wrapped(
        &mut self,
        text: &str,
        font: FontSpec,
        rect: RectF,
        color: Rgba,
        h_align: HAlign,
        v_align: VAlign,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let metrics = Metrics::new(font.size_px, font.size_px * 1.3);
        let mut buffer = Buffer::new(&mut self.text.font_system, metrics);
        buffer.set_wrap(&mut self.text.font_system, Wrap::WordOrGlyph);
        buffer.set_size(&mut self.text.font_system, Some(rect.w), Some(rect.h));
        buffer.set_text(
            &mut self.text.font_system,
            text,
            font.attrs(),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut self.text.font_system, false);

        let runs_count = buffer.layout_runs().count().max(1);
        let total_h = runs_count as f32 * metrics.line_height;
        let base_y = match v_align {
            VAlign::Top => rect.y,
            VAlign::Center => rect.y + ((rect.h - total_h) * 0.5).max(0.0),
        };

        let clip_rect = intersect_optional_clip(self.clip, rect);
        let pix_w = self.pixmap.width() as i32;
        let pix_h = self.pixmap.height() as i32;
        let data = self.pixmap.data_mut();
        let text_color = TextColor::rgba(color.r, color.g, color.b, color.a);

        for run in buffer.layout_runs() {
            let line_offset_x = match h_align {
                HAlign::Left => rect.x,
                HAlign::Center => rect.x + (rect.w - run.line_w) * 0.5,
                HAlign::Right => rect.right() - run.line_w,
            };
            for glyph in run.glyphs.iter() {
                let physical = glyph.physical((line_offset_x, base_y + run.line_y), 1.0);
                self.text.swash_cache.with_pixels(
                    &mut self.text.font_system,
                    physical.cache_key,
                    text_color,
                    |gx, gy, gcolor| {
                        let px = physical.x + gx;
                        let py = physical.y + gy;
                        if px < 0 || py < 0 || px >= pix_w || py >= pix_h {
                            return;
                        }
                        if !clip_rect.contains(px as f32, py as f32) {
                            return;
                        }
                        blend_pixel_premul(
                            data,
                            (py as usize * pix_w as usize + px as usize) * 4,
                            gcolor.r(),
                            gcolor.g(),
                            gcolor.b(),
                            gcolor.a(),
                        );
                    },
                );
            }
        }
    }

    fn ellipsize(&mut self, text: &str, font: FontSpec, max_w: f32) -> String {
        if self.text.measure_width(text, font) <= max_w {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let mut candidate: String = chars[..mid].iter().collect();
            candidate.push('…');
            if self.text.measure_width(&candidate, font) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        out
    }

    fn blit_text_buffer(
        &mut self,
        buffer: &Buffer,
        offset_x: f32,
        offset_y: f32,
        bounds: RectF,
        color: Rgba,
    ) {
        let clip_rect = intersect_optional_clip(self.clip, bounds);
        let pix_w = self.pixmap.width() as i32;
        let pix_h = self.pixmap.height() as i32;
        let data = self.pixmap.data_mut();
        let text_color = TextColor::rgba(color.r, color.g, color.b, color.a);

        buffer.draw(
            &mut self.text.font_system,
            &mut self.text.swash_cache,
            text_color,
            |gx, gy, w, h, gcolor| {
                let a = gcolor.a();
                if a == 0 {
                    return;
                }
                let x0 = offset_x.round() as i32 + gx;
                let y0 = offset_y.round() as i32 + gy;
                for dy in 0..h as i32 {
                    let py = y0 + dy;
                    if py < 0 || py >= pix_h {
                        continue;
                    }
                    for dx in 0..w as i32 {
                        let px = x0 + dx;
                        if px < 0 || px >= pix_w {
                            continue;
                        }
                        if !clip_rect.contains(px as f32, py as f32) {
                            continue;
                        }
                        blend_pixel_premul(
                            data,
                            (py as usize * pix_w as usize + px as usize) * 4,
                            gcolor.r(),
                            gcolor.g(),
                            gcolor.b(),
                            a,
                        );
                    }
                }
            },
        );
    }
}

pub fn blend(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba::rgb(
        (a.r as f32 + (b.r as f32 - a.r as f32) * t).clamp(0.0, 255.0) as u8,
        (a.g as f32 + (b.g as f32 - a.g as f32) * t).clamp(0.0, 255.0) as u8,
        (a.b as f32 + (b.b as f32 - a.b as f32) * t).clamp(0.0, 255.0) as u8,
    )
}

#[inline]
fn to_skia_color(c: Rgba) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a)
}

#[inline]
fn blend_pixel_premul(data: &mut [u8], idx: usize, sr: u8, sg: u8, sb: u8, sa: u8) {
    if sa == 0 {
        return;
    }
    if sa == 255 {
        data[idx] = sr;
        data[idx + 1] = sg;
        data[idx + 2] = sb;
        data[idx + 3] = 255;
        return;
    }
    let a = sa as u32;
    let inv = 255 - a;
    let dr = data[idx] as u32;
    let dg = data[idx + 1] as u32;
    let db = data[idx + 2] as u32;
    let da = data[idx + 3] as u32;
    data[idx] = ((sr as u32 * a + dr * inv + 127) / 255) as u8;
    data[idx + 1] = ((sg as u32 * a + dg * inv + 127) / 255) as u8;
    data[idx + 2] = ((sb as u32 * a + db * inv + 127) / 255) as u8;
    data[idx + 3] = (a + (da * inv + 127) / 255).min(255) as u8;
}

fn intersect_optional_clip(outer: Option<RectF>, inner: RectF) -> RectF {
    match outer {
        None => inner,
        Some(o) => {
            let x1 = o.x.max(inner.x);
            let y1 = o.y.max(inner.y);
            let x2 = o.right().min(inner.right());
            let y2 = o.bottom().min(inner.bottom());
            RectF::new(x1, y1, (x2 - x1).max(0.0), (y2 - y1).max(0.0))
        }
    }
}

fn rounded_rect_path(rect: RectF, radius: f32) -> Option<Path> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let r = radius.clamp(0.5, (rect.w.min(rect.h) * 0.5).max(0.5));
    // Magic cubic Bezier approximation for quarter circle
    let k = r * 0.55228475;
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.right();
    let y1 = rect.bottom();

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    pb.close();
    pb.finish()
}

fn ellipse_path(rect: RectF) -> Option<Path> {
    let r = Rect::from_xywh(rect.x, rect.y, rect.w.max(0.5), rect.h.max(0.5))?;
    PathBuilder::from_oval(r)
}

#[allow(dead_code)]
fn _pattern_unused(_: Pattern) {}

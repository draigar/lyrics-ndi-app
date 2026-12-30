use std::collections::HashMap;
use std::path::PathBuf;

use fontdue::{Font, FontSettings, Metrics};

use crate::sorter::Card;

pub const FRAME_WIDTH: usize = 1920;
pub const FRAME_HEIGHT: usize = 1080;

/// Background mode for the 1920x1080 NDI BGRA frame, switchable live at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BackgroundMode {
    /// Full 1920x1080 transparent `(0, 0, 0, 0)` everywhere, glyphs only.
    #[default]
    Alpha,
    /// Pure magenta `#FF00FF` opaque background for chroma keying.
    Chroma,
    /// Transparent frame with a solid/translucent lower-third box behind the active card.
    Solid { color: [u8; 3], opacity: f32 },
}

/// Horizontal alignment for lower-third text inside the 1920x1080 frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Visual configuration for rendering a `Card` into a 1920x1080 BGRA frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSettings {
    pub background: BackgroundMode,
    pub margin_left: u32,
    pub margin_bottom: u32,
    pub font_size: f32,
    pub text_color: [u8; 3],
    pub align: TextAlign,
    pub max_width_pct: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            background: BackgroundMode::Alpha,
            margin_left: 96,
            margin_bottom: 72,
            font_size: 48.0,
            text_color: [255, 255, 255],
            align: TextAlign::Left,
            max_width_pct: 90.0,
        }
    }
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct GlyphKey {
    ch: char,
    size_tenths: u32,
}

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

/// Small glyph atlas backed by `fontdue` (or a tiny built-in fallback if no TTF is present).
pub struct FrameRenderer {
    font: Option<Font>,
    font_source: String,
    atlas: HashMap<GlyphKey, CachedGlyph>,
}

impl FrameRenderer {
    pub fn new() -> Self {
        let (font, font_source) = load_system_font();
        Self {
            font,
            font_source,
            atlas: HashMap::new(),
        }
    }

    pub fn font_source(&self) -> &str {
        &self.font_source
    }

    /// Compute the effective maximum text line width in pixels for the 1920px frame,
    /// respecting both `max_width_pct` and horizontal margins for Left/Right alignment.
    pub fn effective_max_width_px(settings: &RenderSettings) -> i32 {
        let pct_w = ((FRAME_WIDTH as f32) * (settings.max_width_pct.clamp(20.0, 100.0) / 100.0))
            .round() as i32;
        match settings.align {
            TextAlign::Left => {
                let left = (settings.margin_left as i32).clamp(0, FRAME_WIDTH as i32 - 200);
                pct_w.min(FRAME_WIDTH as i32 - left).max(200)
            }
            TextAlign::Center => pct_w.min(FRAME_WIDTH as i32).max(200),
            TextAlign::Right => {
                let right =
                    (FRAME_WIDTH as i32 - settings.margin_left as i32).clamp(200, FRAME_WIDTH as i32);
                pct_w.min(right).max(200)
            }
        }
    }

    /// Measure a single line's rendered advance width in pixels using the cached glyph atlas.
    pub fn measure_text_px(&mut self, text: &str, font_size: f32) -> f32 {
        self.measure_line_width(text, font_size)
    }

    /// Wrap each line of `card` to fit within `effective_max_width_px(settings)`.
    pub fn layout_card_lines(&mut self, card: &Card, settings: &RenderSettings) -> Vec<String> {
        let max_w = Self::effective_max_width_px(settings) as f32;
        let font_size = settings.font_size.clamp(16.0, 120.0);
        card.lines
            .iter()
            .flat_map(|line| {
                crate::sorter::wrap_line_with_fit(line, |candidate| {
                    self.measure_text_px(candidate, font_size) <= max_w
                })
            })
            .collect()
    }

    /// Render a card into a 1920x1080 BGRA buffer (`len == FRAME_WIDTH * FRAME_HEIGHT * 4`).
    ///
    /// Alpha format decision:
    /// `NDIlib_FourCC_type_BGRA` expects **straight (un-premultiplied) alpha** `[B, G, R, A]`.
    /// Writing premultiplied RGB into a straight-alpha NDI frame causes receivers (vMix/OBS) to
    /// multiply by alpha a second time, producing dark halos on anti-aliased glyph edges.
    /// We therefore composite in linear/premultiplied space during rasterization and un-premultiply
    /// back to straight `[B, G, R, A]` before storing each pixel. On a fully transparent backdrop
    /// (`Alpha` mode), glyph edge pixels keep pure `text_color` RGB with `A = glyph_coverage`.
    pub fn render_card(&mut self, card: Option<&Card>, settings: &RenderSettings, buf: &mut Vec<u8>) {
        let needed = FRAME_WIDTH * FRAME_HEIGHT * 4;
        if buf.len() != needed {
            buf.resize(needed, 0);
        }

        // 1. Fill background.
        match settings.background {
            BackgroundMode::Alpha | BackgroundMode::Solid { .. } => {
                buf.fill(0);
            }
            BackgroundMode::Chroma => {
                // Pure magenta #FF00FF in BGRA = [255, 0, 255, 255].
                let (chunks, _) = buf.as_chunks_mut::<4>();
                for px in chunks {
                    px[0] = 255;
                    px[1] = 0;
                    px[2] = 255;
                    px[3] = 255;
                }
            }
        }

        let Some(card) = card else {
            return;
        };
        if card.lines.is_empty() {
            return;
        }

        let font_size = settings.font_size.clamp(16.0, 120.0);
        let line_height = (font_size * 1.28).round() as i32;
        let lines = self.layout_card_lines(card, settings);
        if lines.is_empty() {
            return;
        }

        // Measure line widths to place aligned text and optional Solid backing box.
        let line_widths: Vec<i32> = lines
            .iter()
            .map(|l| self.measure_line_width(l, font_size).ceil() as i32)
            .collect();
        let max_line_w = line_widths.iter().copied().max().unwrap_or(0);

        let ascent = self.font_ascent(font_size);
        let descent = self.font_descent(font_size);
        let num_lines = lines.len() as i32;

        // Bottom-most baseline sits above `margin_bottom` and descent.
        let bottom_y = FRAME_HEIGHT as i32 - settings.margin_bottom as i32;
        let last_baseline = bottom_y - descent;
        let first_baseline = last_baseline - (num_lines - 1) * line_height;
        let left_x = (settings.margin_left as i32).clamp(0, FRAME_WIDTH as i32 - 200);
        let right_x =
            (FRAME_WIDTH as i32 - settings.margin_left as i32).clamp(200, FRAME_WIDTH as i32);
        let center_x = FRAME_WIDTH as i32 / 2;

        if let BackgroundMode::Solid { color, opacity } = settings.background {
            let pad_x = 24;
            let pad_y = 16;
            let (raw_x0, raw_x1) = match settings.align {
                TextAlign::Left => (left_x - pad_x, left_x + max_line_w + pad_x),
                TextAlign::Center => (
                    center_x - max_line_w / 2 - pad_x,
                    center_x + (max_line_w + 1) / 2 + pad_x,
                ),
                TextAlign::Right => (right_x - max_line_w - pad_x, right_x + pad_x),
            };
            let box_x0 = raw_x0.max(0);
            let box_y0 = (first_baseline - ascent - pad_y).max(0);
            let box_x1 = raw_x1.min(FRAME_WIDTH as i32);
            let box_y1 = (bottom_y + pad_y).min(FRAME_HEIGHT as i32);
            let box_alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
            fill_rect_straight(buf, box_x0, box_y0, box_x1, box_y1, color, box_alpha);
        }

        // Rasterize each line's glyphs. Labels are internal only and never rendered.
        for (idx, line) in lines.iter().enumerate() {
            let baseline_y = first_baseline + (idx as i32) * line_height;
            let line_w = line_widths[idx];
            let start_x = match settings.align {
                TextAlign::Left => left_x,
                TextAlign::Center => center_x - line_w / 2,
                TextAlign::Right => right_x - line_w,
            };
            self.draw_line(buf, line, start_x, baseline_y, font_size, settings.text_color);
        }
    }

    fn font_ascent(&self, font_size: f32) -> i32 {
        if let Some(font) = &self.font
            && let Some(lm) = font.horizontal_line_metrics(font_size)
        {
            return lm.ascent.ceil() as i32;
        }
        (font_size * 0.8).ceil() as i32
    }

    fn font_descent(&self, font_size: f32) -> i32 {
        if let Some(font) = &self.font
            && let Some(lm) = font.horizontal_line_metrics(font_size)
        {
            return (-lm.descent).ceil().max(0.0) as i32;
        }
        (font_size * 0.22).ceil() as i32
    }

    fn get_or_rasterize(&mut self, ch: char, font_size: f32) -> Option<&CachedGlyph> {
        let font = self.font.as_ref()?;
        let size_tenths = (font_size * 10.0).round() as u32;
        let key = GlyphKey { ch, size_tenths };
        if !self.atlas.contains_key(&key) {
            let (metrics, bitmap) = font.rasterize(ch, font_size);
            self.atlas.insert(key.clone(), CachedGlyph { metrics, bitmap });
        }
        self.atlas.get(&key)
    }

    fn measure_line_width(&mut self, line: &str, font_size: f32) -> f32 {
        if self.font.is_none() {
            return (line.chars().count() as f32) * (font_size * 0.6);
        }
        let mut pen_x = 0.0f32;
        for ch in line.chars() {
            if let Some(glyph) = self.get_or_rasterize(ch, font_size) {
                pen_x += glyph.metrics.advance_width;
            }
        }
        pen_x
    }

    fn draw_line(
        &mut self,
        buf: &mut [u8],
        line: &str,
        start_x: i32,
        baseline_y: i32,
        font_size: f32,
        rgb: [u8; 3],
    ) {
        if self.font.is_none() {
            return;
        }
        let mut pen_x = start_x as f32;
        for ch in line.chars() {
            let Some(glyph) = self.get_or_rasterize(ch, font_size) else {
                continue;
            };
            let m = glyph.metrics;
            let gx0 = pen_x.round() as i32 + m.xmin;
            let gy0 = baseline_y - m.ymin - m.height as i32;

            for row in 0..m.height {
                let py = gy0 + row as i32;
                if py < 0 || py >= FRAME_HEIGHT as i32 {
                    continue;
                }
                for col in 0..m.width {
                    let px = gx0 + col as i32;
                    if px < 0 || px >= FRAME_WIDTH as i32 {
                        continue;
                    }
                    let cov = glyph.bitmap[row * m.width + col];
                    if cov == 0 {
                        continue;
                    }
                    let offset = ((py as usize) * FRAME_WIDTH + (px as usize)) * 4;
                    blend_straight_pixel(&mut buf[offset..offset + 4], rgb, cov);
                }
            }
            pen_x += m.advance_width;
        }
    }
}

impl Default for FrameRenderer {
    fn default() -> Self {
        Self::new()
    }
}

fn fill_rect_straight(
    buf: &mut [u8],
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    rgb: [u8; 3],
    alpha: u8,
) {
    if alpha == 0 || x0 >= x1 || y0 >= y1 {
        return;
    }
    for py in y0..y1 {
        let row_start = (py as usize) * FRAME_WIDTH * 4;
        for px in x0..x1 {
            let offset = row_start + (px as usize) * 4;
            blend_straight_pixel(&mut buf[offset..offset + 4], rgb, alpha);
        }
    }
}

/// Porter-Duff "src over dst" operating on straight-alpha BGRA pixels and outputting
/// straight-alpha BGRA pixels (no dark edge halos on transparent NDI backgrounds).
#[inline]
fn blend_straight_pixel(dst: &mut [u8], src_rgb: [u8; 3], src_a: u8) {
    if src_a == 255 {
        dst[0] = src_rgb[2];
        dst[1] = src_rgb[1];
        dst[2] = src_rgb[0];
        dst[3] = 255;
        return;
    }

    let da = dst[3];
    if da == 0 {
        // Backdrop is fully transparent: keep pure straight source RGB with source coverage alpha.
        dst[0] = src_rgb[2];
        dst[1] = src_rgb[1];
        dst[2] = src_rgb[0];
        dst[3] = src_a;
        return;
    }

    if da == 255 {
        let sa = src_a as u16;
        let inv = 255 - sa;
        dst[0] = ((src_rgb[2] as u16 * sa + dst[0] as u16 * inv + 127) / 255) as u8;
        dst[1] = ((src_rgb[1] as u16 * sa + dst[1] as u16 * inv + 127) / 255) as u8;
        dst[2] = ((src_rgb[0] as u16 * sa + dst[2] as u16 * inv + 127) / 255) as u8;
        dst[3] = 255;
        return;
    }

    let sa_f = src_a as f32 / 255.0;
    let da_f = da as f32 / 255.0;
    let inv = 1.0 - sa_f;
    let out_a = sa_f + da_f * inv;
    if out_a <= 0.0 {
        dst.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    let out_b = (src_rgb[2] as f32 * sa_f + dst[0] as f32 * da_f * inv) / out_a;
    let out_g = (src_rgb[1] as f32 * sa_f + dst[1] as f32 * da_f * inv) / out_a;
    let out_r = (src_rgb[0] as f32 * sa_f + dst[2] as f32 * da_f * inv) / out_a;

    dst[0] = out_b.round().clamp(0.0, 255.0) as u8;
    dst[1] = out_g.round().clamp(0.0, 255.0) as u8;
    dst[2] = out_r.round().clamp(0.0, 255.0) as u8;
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn load_system_font() -> (Option<Font>, String) {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("font.ttf"));
        candidates.push(dir.join("assets/font.ttf"));
    }
    candidates.push(PathBuf::from("assets/font.ttf"));

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"));
        candidates.push(PathBuf::from("/System/Library/Fonts/Supplemental/Verdana.ttf"));
        candidates.push(PathBuf::from("/System/Library/Fonts/Helvetica.ttc"));
    }

    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\arial.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\verdana.ttf"));
    }

    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"));
        candidates.push(PathBuf::from(
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ));
    }

    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(font) = Font::from_bytes(bytes, FontSettings::default())
        {
            return (Some(font), path.display().to_string());
        }
    }

    (None, "none (no system font found)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_alpha_blending_avoids_dark_halos() {
        let mut px = [0, 0, 0, 0];
        // Half-coverage white glyph onto transparent background must remain pure white RGB with alpha=128.
        blend_straight_pixel(&mut px, [255, 255, 255], 128);
        assert_eq!(px, [255, 255, 255, 128]);
    }

    #[test]
    fn chroma_and_alpha_modes_produce_expected_background() {
        let mut renderer = FrameRenderer::new();
        let mut buf = Vec::new();
        let card = Card {
            label: Some("Chorus".into()),
            lines: vec!["How great is our God".into()],
        };

        renderer.render_card(
            Some(&card),
            &RenderSettings {
                background: BackgroundMode::Alpha,
                ..Default::default()
            },
            &mut buf,
        );
        assert_eq!(buf.len(), FRAME_WIDTH * FRAME_HEIGHT * 4);
        assert_eq!(&buf[0..4], &[0, 0, 0, 0]);

        renderer.render_card(
            Some(&card),
            &RenderSettings {
                background: BackgroundMode::Chroma,
                ..Default::default()
            },
            &mut buf,
        );
        assert_eq!(&buf[0..4], &[255, 0, 255, 255]);
    }

    #[test]
    fn solid_box_renders_translucent_backing_with_transparent_top() {
        let mut renderer = FrameRenderer::new();
        let mut buf = Vec::new();
        let card = Card {
            label: None,
            lines: vec!["Amazing grace".into()],
        };
        renderer.render_card(
            Some(&card),
            &RenderSettings {
                background: BackgroundMode::Solid {
                    color: [10, 20, 30],
                    opacity: 0.5,
                },
                ..Default::default()
            },
            &mut buf,
        );
        // Top-left corner stays transparent.
        assert_eq!(&buf[0..4], &[0, 0, 0, 0]);
        // Bottom-left margin area inside the box has non-zero alpha.
        let sample_y = FRAME_HEIGHT - 80;
        let sample_x = 96;
        let off = (sample_y * FRAME_WIDTH + sample_x) * 4;
        assert!(buf[off + 3] > 0);
    }

    #[test]
    fn effective_max_width_defaults_to_ninety_percent_and_scales() {
        let base = RenderSettings::default();
        assert_eq!(base.max_width_pct, 90.0);
        assert_eq!(base.align, TextAlign::Left);
        // 90% of 1920 = 1728 (<= 1920 - 96 = 1824)
        assert_eq!(FrameRenderer::effective_max_width_px(&base), 1728);
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                align: TextAlign::Center,
                ..base
            }),
            1728
        );
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                align: TextAlign::Right,
                ..base
            }),
            1728
        );
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                max_width_pct: 50.0,
                ..base
            }),
            960
        );
        // Left alignment clamps to remaining frame space when margin is large.
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                margin_left: 500,
                max_width_pct: 90.0,
                align: TextAlign::Left,
                ..base
            }),
            1420
        );
    }

    #[test]
    fn alignment_positions_pixels_left_center_and_right() {
        let mut renderer = FrameRenderer::new();
        if renderer.font.is_none() {
            return;
        }
        let mut buf = Vec::new();
        let card = Card {
            label: None,
            lines: vec!["Grace".into()],
        };

        let bbox_center_x = |buf: &[u8]| -> f32 {
            let mut min_x = FRAME_WIDTH;
            let mut max_x = 0usize;
            for y in 0..FRAME_HEIGHT {
                let row = y * FRAME_WIDTH * 4;
                for x in 0..FRAME_WIDTH {
                    if buf[row + x * 4 + 3] > 0 {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                    }
                }
            }
            assert!(min_x <= max_x, "expected rendered glyph pixels");
            (min_x + max_x) as f32 * 0.5
        };

        renderer.render_card(
            Some(&card),
            &RenderSettings {
                align: TextAlign::Left,
                ..Default::default()
            },
            &mut buf,
        );
        let left_cx = bbox_center_x(&buf);
        assert!(left_cx < FRAME_WIDTH as f32 / 3.0, "left_cx={left_cx}");

        renderer.render_card(
            Some(&card),
            &RenderSettings {
                align: TextAlign::Center,
                ..Default::default()
            },
            &mut buf,
        );
        let center_cx = bbox_center_x(&buf);
        assert!(
            (center_cx - FRAME_WIDTH as f32 * 0.5).abs() < 20.0,
            "center_cx={center_cx}"
        );

        renderer.render_card(
            Some(&card),
            &RenderSettings {
                align: TextAlign::Right,
                ..Default::default()
            },
            &mut buf,
        );
        let right_cx = bbox_center_x(&buf);
        assert!(
            right_cx > FRAME_WIDTH as f32 * (2.0 / 3.0),
            "right_cx={right_cx}"
        );
    }

    #[test]
    fn layout_card_lines_wraps_at_max_width_pct() {
        let mut renderer = FrameRenderer::new();
        let line_70 = "Amazing grace how sweet the sound that saved a wretch like me today";
        let card_70 = Card {
            label: None,
            lines: vec![line_70.into()],
        };
        let wide = renderer.layout_card_lines(&card_70, &RenderSettings::default());
        assert_eq!(wide.len(), 1, "70-char line should fit on 1 line at 90% width");

        let narrow = renderer.layout_card_lines(
            &card_70,
            &RenderSettings {
                max_width_pct: 40.0,
                ..Default::default()
            },
        );
        assert!(narrow.len() >= 2, "70-char line should wrap at 40% width");

        let line_120 = "The splendor of the King clothed in majesty let all the earth rejoice and sing His praises forevermore throughout the night";
        let card_120 = Card {
            label: None,
            lines: vec![line_120.into()],
        };
        let wrapped_90 = renderer.layout_card_lines(&card_120, &RenderSettings::default());
        assert!(wrapped_90.len() >= 2, "120-char line should wrap at 90% width");
    }
}

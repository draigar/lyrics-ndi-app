use std::collections::HashMap;
use std::path::PathBuf;

use fontdue::{Font, FontSettings, Metrics};
use serde::{Deserialize, Serialize};

use crate::fonts::{FontCatalog, FontFaceData};
use crate::sorter::{Card, StyledCard, wrap_styled_line_with_fit};
use crate::style::{CharStyle, SizingMode};

pub const FRAME_WIDTH: usize = 1920;
pub const FRAME_HEIGHT: usize = 1080;

pub const MIN_FONT_SIZE: f32 = 12.0;
pub const MAX_FONT_SIZE: f32 = 120.0;
pub const LOWER_THIRD_MIN_FLOOR: f32 = 26.0;
pub const LOWER_THIRD_MAX_SIZE: f32 = 68.0;
pub const FULL_VIEW_MIN_FLOOR: f32 = 36.0;
pub const FULL_VIEW_MAX_SIZE: f32 = 92.0;
pub const AUTO_CARD_MIN_SIZE: f32 = LOWER_THIRD_MIN_FLOOR;
pub const AUTO_CARD_MAX_SIZE: f32 = LOWER_THIRD_MAX_SIZE;
pub const UNIFORM_SONG_MIN_SIZE: f32 = LOWER_THIRD_MIN_FLOOR;
pub const UNIFORM_SONG_MAX_SIZE: f32 = LOWER_THIRD_MAX_SIZE;

pub const FULL_VIEW_SAFE_WIDTH_PCT: f32 = 82.0;
pub const FULL_VIEW_SAFE_HEIGHT_PCT: f32 = 76.0;

/// Projection layout mode, configured independently for Worship and Scripture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayLayout {
    #[default]
    LowerThird,
    FullView,
}

impl DisplayLayout {
    pub fn min_floor(self) -> f32 {
        match self {
            Self::LowerThird => LOWER_THIRD_MIN_FLOOR,
            Self::FullView => FULL_VIEW_MIN_FLOOR,
        }
    }

    pub fn max_auto_size(self) -> f32 {
        match self {
            Self::LowerThird => LOWER_THIRD_MAX_SIZE,
            Self::FullView => FULL_VIEW_MAX_SIZE,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LowerThird => "Lower Third",
            Self::FullView => "Full View",
        }
    }
}

/// Background mode for the 1920x1080 NDI BGRA frame, switchable live at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum BackgroundMode {
    /// Full 1920x1080 transparent `(0, 0, 0, 0)` everywhere, glyphs only.
    #[default]
    Alpha,
    /// Pure magenta `#FF00FF` opaque background for chroma keying.
    Chroma,
    /// Transparent frame with a solid/translucent box behind the active card.
    Solid { color: [u8; 3], opacity: f32 },
}

/// Horizontal alignment for text inside the 1920x1080 frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Visual configuration for rendering a `Card` / `StyledCard` into a 1920x1080 BGRA frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderSettings {
    pub layout: DisplayLayout,
    pub background: BackgroundMode,
    pub margin_left: u32,
    pub margin_bottom: u32,
    pub font_size: f32,
    pub sizing_mode: SizingMode,
    pub font_family: String,
    pub text_color: [u8; 3],
    pub align: TextAlign,
    pub max_width_pct: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            layout: DisplayLayout::LowerThird,
            background: BackgroundMode::Alpha,
            margin_left: 96,
            margin_bottom: 72,
            font_size: 48.0,
            sizing_mode: SizingMode::Custom,
            font_family: String::new(),
            text_color: [255, 255, 255],
            align: TextAlign::Left,
            max_width_pct: 90.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
struct GlyphKey {
    ch: char,
    size_tenths: u32,
    variant: u8,
}

struct CachedGlyph {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance_width: f32,
    bitmap: Vec<u8>,
}

/// Glyph atlas and rasterizer supporting system font families, native/synthetic bold & italic,
/// underline, strikethrough, and automatic sizing modes.
pub struct FrameRenderer {
    loaded_family: String,
    font_source: String,
    regular: Option<Font>,
    bold: Option<Font>,
    italic: Option<Font>,
    bold_italic: Option<Font>,
    atlas: HashMap<GlyphKey, CachedGlyph>,
}

impl FrameRenderer {
    pub fn new() -> Self {
        let catalog = FontCatalog::global();
        let default_family = catalog.default_family();
        let mut renderer = Self {
            loaded_family: String::new(),
            font_source: String::new(),
            regular: None,
            bold: None,
            italic: None,
            bold_italic: None,
            atlas: HashMap::new(),
        };
        renderer.set_font_family(&default_family);
        renderer
    }

    pub fn font_source(&self) -> &str {
        &self.font_source
    }

    pub fn loaded_family(&self) -> &str {
        &self.loaded_family
    }

    pub fn has_native_bold(&self) -> bool {
        self.bold.is_some()
    }

    pub fn has_native_italic(&self) -> bool {
        self.italic.is_some()
    }

    /// Switch the active font family (loading Regular, Bold, Italic, BoldItalic faces if available).
    pub fn set_font_family(&mut self, family: &str) {
        let target = if family.trim().is_empty() {
            FontCatalog::global().default_family()
        } else {
            family.to_string()
        };

        if self.loaded_family == target && self.regular.is_some() {
            return;
        }

        if let Some(set) = FontCatalog::global().resolve_family(&target)
            && let Some(reg) = parse_fontdue_face(&set.regular)
        {
            self.regular = Some(reg);
            self.bold = set.bold.as_ref().and_then(parse_fontdue_face);
            self.italic = set.italic.as_ref().and_then(parse_fontdue_face);
            self.bold_italic = set.bold_italic.as_ref().and_then(parse_fontdue_face);
            self.loaded_family = set.family;
            self.font_source = format!("system:{}", self.loaded_family);
            self.atlas.clear();
            return;
        }

        if self.regular.is_none() {
            let (fallback, src) = load_fallback_font();
            self.regular = fallback;
            self.bold = None;
            self.italic = None;
            self.bold_italic = None;
            self.loaded_family = target;
            self.font_source = src;
            self.atlas.clear();
        }
    }

    /// Compute the effective maximum text line width in pixels for the 1920px frame,
    /// respecting `DisplayLayout`, `max_width_pct`, and horizontal margins for Left/Right alignment.
    pub fn effective_max_width_px(settings: &RenderSettings) -> i32 {
        match settings.layout {
            DisplayLayout::FullView => {
                let pct = settings.max_width_pct.clamp(30.0, FULL_VIEW_SAFE_WIDTH_PCT + 6.0);
                ((FRAME_WIDTH as f32) * (pct / 100.0)).round() as i32
            }
            DisplayLayout::LowerThird => {
                let pct_w = ((FRAME_WIDTH as f32)
                    * (settings.max_width_pct.clamp(20.0, 100.0) / 100.0))
                    .round() as i32;
                match settings.align {
                    TextAlign::Left => {
                        let left =
                            (settings.margin_left as i32).clamp(0, FRAME_WIDTH as i32 - 200);
                        pct_w.min(FRAME_WIDTH as i32 - left).max(200)
                    }
                    TextAlign::Center => pct_w.min(FRAME_WIDTH as i32).max(200),
                    TextAlign::Right => {
                        let right = (FRAME_WIDTH as i32 - settings.margin_left as i32)
                            .clamp(200, FRAME_WIDTH as i32);
                        pct_w.min(right).max(200)
                    }
                }
            }
        }
    }

    /// Maximum content height in pixels allowed for text + optional citation badge.
    pub fn effective_max_height_px(settings: &RenderSettings) -> f32 {
        match settings.layout {
            DisplayLayout::LowerThird => {
                (FRAME_HEIGHT as f32 - settings.margin_bottom as f32 - 48.0).clamp(130.0, 160.0)
            }
            DisplayLayout::FullView => (FRAME_HEIGHT as f32) * (FULL_VIEW_SAFE_HEIGHT_PCT / 100.0),
        }
    }

    /// Compute the citation header font size proportional to the body font size.
    pub fn citation_font_size(body_font_size: f32, layout: DisplayLayout) -> f32 {
        match layout {
            DisplayLayout::LowerThird => (body_font_size * 0.56).clamp(18.0, 34.0),
            DisplayLayout::FullView => (body_font_size * 0.52).clamp(24.0, 44.0),
        }
    }

    /// Measure a single plain line's rendered advance width in pixels.
    pub fn measure_text_px(&mut self, text: &str, font_size: f32) -> f32 {
        self.measure_styled_line_width(text, &[], font_size)
    }

    /// Measure a styled line's rendered advance width in pixels (accounting for bold characters).
    pub fn measure_styled_text_px(
        &mut self,
        text: &str,
        styles: &[CharStyle],
        font_size: f32,
    ) -> f32 {
        self.measure_styled_line_width(text, styles, font_size)
    }

    /// Resolve the actual pixel font size to use for `card` given `settings.sizing_mode`.
    pub fn resolve_font_size_for_card(
        &mut self,
        card: &StyledCard,
        settings: &RenderSettings,
    ) -> f32 {
        self.set_font_family(&settings.font_family);
        let min_floor = settings.layout.min_floor();
        let max_auto = settings.layout.max_auto_size();
        match settings.sizing_mode {
            SizingMode::Custom => settings.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            SizingMode::AutoCard => self.fit_font_size_for_lines(
                &card.card.lines,
                &card.line_styles,
                card.citation.is_some(),
                settings,
                min_floor,
                max_auto,
            ),
            SizingMode::UniformSong => settings.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        }
    }

    /// Compute one uniform font size across all cards in a song so every line fits cleanly
    /// without resizing between slides.
    pub fn compute_uniform_song_font_size(
        &mut self,
        cards: &[StyledCard],
        settings: &RenderSettings,
    ) -> f32 {
        self.set_font_family(&settings.font_family);
        let min_floor = settings.layout.min_floor();
        let max_auto = settings.layout.max_auto_size();
        if cards.is_empty() {
            return max_auto;
        }
        let mut best = max_auto;
        for card in cards {
            let card_fit = self.fit_font_size_for_lines(
                &card.card.lines,
                &card.line_styles,
                card.citation.is_some(),
                settings,
                min_floor,
                max_auto,
            );
            best = best.min(card_fit);
        }
        best
    }

    /// Check whether `card` fits cleanly inside `settings.layout`'s safe box at `min_floor`.
    pub fn fits_at_min_floor(&mut self, card: &StyledCard, settings: &RenderSettings) -> bool {
        self.set_font_family(&settings.font_family);
        let min_floor = settings.layout.min_floor();
        self.block_fits_at_size(
            &card.card.lines,
            &card.line_styles,
            card.citation.is_some(),
            settings,
            min_floor,
        )
    }

    fn block_fits_at_size(
        &mut self,
        lines: &[String],
        line_styles: &[Vec<CharStyle>],
        has_citation: bool,
        settings: &RenderSettings,
        font_size: f32,
    ) -> bool {
        let max_w = Self::effective_max_width_px(settings) as f32;
        let max_h = Self::effective_max_height_px(settings);

        let mut wrapped_count = 0usize;
        for (idx, line) in lines.iter().enumerate() {
            let styles = line_styles.get(idx).map_or(&[][..], Vec::as_slice);
            let wrapped = wrap_styled_line_with_fit(line, styles, |cand, cand_styles| {
                self.measure_styled_line_width(cand, cand_styles, font_size) <= max_w
            });
            for (wline, wstyles) in &wrapped {
                if self.measure_styled_line_width(wline, wstyles, font_size) > max_w {
                    return false;
                }
            }
            wrapped_count += wrapped.len();
        }
        let body_h = (wrapped_count.max(1) as f32) * (font_size * 1.28);
        let cit_h = if has_citation {
            let csz = Self::citation_font_size(font_size, settings.layout);
            csz * 1.25 + (font_size * 0.35).max(12.0)
        } else {
            0.0
        };
        body_h + cit_h <= max_h
    }

    fn fit_font_size_for_lines(
        &mut self,
        lines: &[String],
        line_styles: &[Vec<CharStyle>],
        has_citation: bool,
        settings: &RenderSettings,
        min_px: f32,
        max_px: f32,
    ) -> f32 {
        if lines.is_empty() {
            return max_px;
        }
        let mut lo = min_px;
        let mut hi = max_px;
        let mut best = min_px;

        for _ in 0..14 {
            let mid = ((lo + hi) * 0.5).floor();
            if self.block_fits_at_size(lines, line_styles, has_citation, settings, mid) {
                best = mid;
                lo = mid + 1.0;
            } else {
                hi = mid - 1.0;
            }
        }
        best.clamp(min_px, max_px)
    }

    /// Wrap each line of `card` to fit within `effective_max_width_px(settings)`.
    pub fn layout_card_lines(&mut self, card: &Card, settings: &RenderSettings) -> Vec<String> {
        let styled = StyledCard::plain(card.clone());
        self.layout_styled_card_lines(&styled, settings)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    /// Wrap each styled line of `card` to fit within `effective_max_width_px(settings)` at the
    /// resolved font size.
    pub fn layout_styled_card_lines(
        &mut self,
        card: &StyledCard,
        settings: &RenderSettings,
    ) -> Vec<(String, Vec<CharStyle>)> {
        let max_w = Self::effective_max_width_px(settings) as f32;
        let font_size = self.resolve_font_size_for_card(card, settings);
        card.card
            .lines
            .iter()
            .enumerate()
            .flat_map(|(idx, line)| {
                let styles = card.line_styles.get(idx).map_or(&[][..], Vec::as_slice);
                wrap_styled_line_with_fit(line, styles, |candidate, cand_styles| {
                    self.measure_styled_line_width(candidate, cand_styles, font_size) <= max_w
                })
            })
            .collect()
    }

    /// Render a plain `Card` into a 1920x1080 BGRA buffer.
    pub fn render_card(&mut self, card: Option<&Card>, settings: &RenderSettings, buf: &mut Vec<u8>) {
        let styled = card.map(|c| StyledCard::plain(c.clone()));
        self.render_styled_card(styled.as_ref(), settings, buf);
    }

    /// Render a `StyledCard` (with Bold, Italic, Underline, Strikethrough, selected system font,
    /// and sizing mode) into a 1920x1080 straight-alpha BGRA buffer.
    pub fn render_styled_card(
        &mut self,
        card: Option<&StyledCard>,
        settings: &RenderSettings,
        buf: &mut Vec<u8>,
    ) {
        self.set_font_family(&settings.font_family);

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
        if card.card.lines.is_empty() {
            return;
        }

        let font_size = self.resolve_font_size_for_card(card, settings);
        let line_height = (font_size * 1.28).round() as i32;
        let lines = self.layout_styled_card_lines(card, settings);
        if lines.is_empty() {
            return;
        }

        // Measure line widths to place aligned text, optional citation header, and optional Solid box.
        let line_widths: Vec<i32> = lines
            .iter()
            .map(|(text, styles)| {
                self.measure_styled_line_width(text, styles, font_size)
                    .ceil() as i32
            })
            .collect();
        let mut max_line_w = line_widths.iter().copied().max().unwrap_or(0);

        let citation_text = card
            .citation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let citation_size = citation_text
            .map(|_| Self::citation_font_size(font_size, settings.layout))
            .unwrap_or(0.0);
        let citation_gap = if citation_text.is_some() {
            (font_size * 0.35).round().max(12.0) as i32
        } else {
            0
        };
        let citation_styles: Vec<CharStyle> = citation_text
            .map(|s| {
                vec![
                    CharStyle {
                        bold: true,
                        ..CharStyle::normal()
                    };
                    s.chars().count()
                ]
            })
            .unwrap_or_default();
        let citation_w = citation_text
            .map(|s| {
                self.measure_styled_line_width(s, &citation_styles, citation_size)
                    .ceil() as i32
            })
            .unwrap_or(0);
        max_line_w = max_line_w.max(citation_w);

        let ascent = self.font_ascent(font_size);
        let descent = self.font_descent(font_size);
        let cit_ascent = if citation_text.is_some() {
            self.font_ascent(citation_size)
        } else {
            0
        };
        let cit_descent = if citation_text.is_some() {
            self.font_descent(citation_size)
        } else {
            0
        };
        let cit_block_h = if citation_text.is_some() {
            cit_ascent + cit_descent + citation_gap
        } else {
            0
        };
        let num_lines = lines.len() as i32;
        let body_block_h = (num_lines - 1) * line_height + ascent + descent;
        let total_block_h = cit_block_h + body_block_h;

        let center_x = FRAME_WIDTH as i32 / 2;
        let safe_w = Self::effective_max_width_px(settings);
        let (left_x, right_x) = match settings.layout {
            DisplayLayout::LowerThird => (
                (settings.margin_left as i32).clamp(0, FRAME_WIDTH as i32 - 200),
                (FRAME_WIDTH as i32 - settings.margin_left as i32).clamp(200, FRAME_WIDTH as i32),
            ),
            DisplayLayout::FullView => {
                let lx = (center_x - safe_w / 2).max(48);
                let rx = (center_x + safe_w / 2).min(FRAME_WIDTH as i32 - 48);
                (lx, rx)
            }
        };

        let (block_top_y, first_baseline, bottom_y) = match settings.layout {
            DisplayLayout::LowerThird => {
                let bottom = FRAME_HEIGHT as i32 - settings.margin_bottom as i32;
                let last_base = bottom - descent;
                let first_base = last_base - (num_lines - 1) * line_height;
                let top = first_base - ascent - cit_block_h;
                (top, first_base, bottom)
            }
            DisplayLayout::FullView => {
                let top = ((FRAME_HEIGHT as i32) - total_block_h) / 2;
                let first_base = top + cit_block_h + ascent;
                let bottom = top + total_block_h;
                (top, first_base, bottom)
            }
        };

        if let BackgroundMode::Solid { color, opacity } = settings.background {
            let pad_x = match settings.layout {
                DisplayLayout::LowerThird => 28,
                DisplayLayout::FullView => 56,
            };
            let pad_y = match settings.layout {
                DisplayLayout::LowerThird => 18,
                DisplayLayout::FullView => 40,
            };
            let (raw_x0, raw_x1) = match settings.align {
                TextAlign::Left => (left_x - pad_x, left_x + max_line_w + pad_x),
                TextAlign::Center => (
                    center_x - max_line_w / 2 - pad_x,
                    center_x + (max_line_w + 1) / 2 + pad_x,
                ),
                TextAlign::Right => (right_x - max_line_w - pad_x, right_x + pad_x),
            };
            let box_x0 = raw_x0.max(0);
            let box_y0 = (block_top_y - pad_y).max(0);
            let box_x1 = raw_x1.min(FRAME_WIDTH as i32);
            let box_y1 = (bottom_y + pad_y).min(FRAME_HEIGHT as i32);
            let box_alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
            fill_rect_straight(buf, box_x0, box_y0, box_x1, box_y1, color, box_alpha);
        }

        // Draw optional scripture citation header above the text lines.
        if let Some(cit) = citation_text {
            let cit_baseline = block_top_y + cit_ascent;
            let cit_x = match settings.align {
                TextAlign::Left => left_x,
                TextAlign::Center => center_x - citation_w / 2,
                TextAlign::Right => right_x - citation_w,
            };
            let cit_color = [
                ((settings.text_color[0] as u16 * 3 + 120) / 4).min(255) as u8,
                ((settings.text_color[1] as u16 * 3 + 190) / 4).min(255) as u8,
                255,
            ];
            self.draw_styled_line(
                buf,
                cit,
                &citation_styles,
                cit_x,
                cit_baseline,
                citation_size,
                cit_ascent,
                cit_color,
            );
        }

        // Rasterize each line's glyphs and decorations.
        for (idx, (line, styles)) in lines.iter().enumerate() {
            let baseline_y = first_baseline + (idx as i32) * line_height;
            let line_w = line_widths[idx];
            let start_x = match settings.align {
                TextAlign::Left => left_x,
                TextAlign::Center => center_x - line_w / 2,
                TextAlign::Right => right_x - line_w,
            };
            self.draw_styled_line(
                buf,
                line,
                styles,
                start_x,
                baseline_y,
                font_size,
                ascent,
                settings.text_color,
            );
        }
    }

    fn font_ascent(&self, font_size: f32) -> i32 {
        if let Some(font) = &self.regular
            && let Some(lm) = font.horizontal_line_metrics(font_size)
        {
            return lm.ascent.ceil() as i32;
        }
        (font_size * 0.8).ceil() as i32
    }

    fn font_descent(&self, font_size: f32) -> i32 {
        if let Some(font) = &self.regular
            && let Some(lm) = font.horizontal_line_metrics(font_size)
        {
            return (-lm.descent).ceil().max(0.0) as i32;
        }
        (font_size * 0.22).ceil() as i32
    }

    fn get_or_rasterize(
        &mut self,
        ch: char,
        font_size: f32,
        bold: bool,
        italic: bool,
    ) -> Option<&CachedGlyph> {
        self.regular.as_ref()?;
        let size_tenths = (font_size * 10.0).round() as u32;
        let variant = ((bold as u8) << 1) | (italic as u8);
        let key = GlyphKey {
            ch,
            size_tenths,
            variant,
        };

        if !self.atlas.contains_key(&key) {
            let (font, synth_bold, synth_italic) = match (bold, italic) {
                (false, false) => (self.regular.as_ref()?, false, false),
                (true, false) => match &self.bold {
                    Some(f) => (f, false, false),
                    None => (self.regular.as_ref()?, true, false),
                },
                (false, true) => match &self.italic {
                    Some(f) => (f, false, false),
                    None => (self.regular.as_ref()?, false, true),
                },
                (true, true) => match &self.bold_italic {
                    Some(f) => (f, false, false),
                    None => match (&self.bold, &self.italic) {
                        (Some(f), None) => (f, false, true),
                        (None, Some(f)) => (f, true, false),
                        _ => (self.regular.as_ref()?, true, true),
                    },
                },
            };

            let (metrics, bitmap) = font.rasterize(ch, font_size);
            let cached = build_cached_glyph(metrics, bitmap, font_size, synth_bold, synth_italic);
            self.atlas.insert(key, cached);
        }
        self.atlas.get(&key)
    }

    fn measure_styled_line_width(
        &mut self,
        line: &str,
        styles: &[CharStyle],
        font_size: f32,
    ) -> f32 {
        if self.regular.is_none() {
            return (line.chars().count() as f32) * (font_size * 0.6);
        }
        let mut pen_x = 0.0f32;
        for (idx, ch) in line.chars().enumerate() {
            let st = styles.get(idx).copied().unwrap_or_default();
            if let Some(glyph) = self.get_or_rasterize(ch, font_size, st.bold, st.italic) {
                pen_x += glyph.advance_width;
            }
        }
        pen_x
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_styled_line(
        &mut self,
        buf: &mut [u8],
        line: &str,
        styles: &[CharStyle],
        start_x: i32,
        baseline_y: i32,
        font_size: f32,
        ascent: i32,
        rgb: [u8; 3],
    ) {
        if self.regular.is_none() {
            return;
        }
        let mut pen_x = start_x as f32;
        let mut underline_start: Option<f32> = None;
        let mut strike_start: Option<f32> = None;
        let mut underline_spans: Vec<(i32, i32)> = Vec::new();
        let mut strike_spans: Vec<(i32, i32)> = Vec::new();

        for (idx, ch) in line.chars().enumerate() {
            let st = styles.get(idx).copied().unwrap_or_default();

            if st.underline {
                underline_start.get_or_insert(pen_x);
            } else if let Some(sx) = underline_start.take() {
                underline_spans.push((sx.round() as i32, pen_x.round() as i32));
            }

            if st.strikethrough {
                strike_start.get_or_insert(pen_x);
            } else if let Some(sx) = strike_start.take() {
                strike_spans.push((sx.round() as i32, pen_x.round() as i32));
            }

            let Some(glyph) = self.get_or_rasterize(ch, font_size, st.bold, st.italic) else {
                continue;
            };
            let gx0 = pen_x.round() as i32 + glyph.xmin;
            let gy0 = baseline_y - glyph.ymin - glyph.height as i32;

            for row in 0..glyph.height {
                let py = gy0 + row as i32;
                if py < 0 || py >= FRAME_HEIGHT as i32 {
                    continue;
                }
                for col in 0..glyph.width {
                    let px = gx0 + col as i32;
                    if px < 0 || px >= FRAME_WIDTH as i32 {
                        continue;
                    }
                    let cov = glyph.bitmap[row * glyph.width + col];
                    if cov == 0 {
                        continue;
                    }
                    let offset = ((py as usize) * FRAME_WIDTH + (px as usize)) * 4;
                    blend_straight_pixel(&mut buf[offset..offset + 4], rgb, cov);
                }
            }
            pen_x += glyph.advance_width;
        }

        if let Some(sx) = underline_start.take() {
            underline_spans.push((sx.round() as i32, pen_x.round() as i32));
        }
        if let Some(sx) = strike_start.take() {
            strike_spans.push((sx.round() as i32, pen_x.round() as i32));
        }

        let thickness = (font_size * 0.055).round().max(2.0) as i32;
        if !underline_spans.is_empty() {
            let uy0 = (baseline_y + (font_size * 0.12).round() as i32).max(0);
            let uy1 = (uy0 + thickness).min(FRAME_HEIGHT as i32);
            for (x0, x1) in underline_spans {
                fill_rect_straight(
                    buf,
                    x0.max(0),
                    uy0,
                    x1.min(FRAME_WIDTH as i32),
                    uy1,
                    rgb,
                    255,
                );
            }
        }
        if !strike_spans.is_empty() {
            let sy0 = (baseline_y - (ascent as f32 * 0.34).round() as i32).max(0);
            let sy1 = (sy0 + thickness).min(FRAME_HEIGHT as i32);
            for (x0, x1) in strike_spans {
                fill_rect_straight(
                    buf,
                    x0.max(0),
                    sy0,
                    x1.min(FRAME_WIDTH as i32),
                    sy1,
                    rgb,
                    255,
                );
            }
        }
    }
}

impl Default for FrameRenderer {
    fn default() -> Self {
        Self::new()
    }
}

fn build_cached_glyph(
    metrics: Metrics,
    bitmap: Vec<u8>,
    font_size: f32,
    synth_bold: bool,
    synth_italic: bool,
) -> CachedGlyph {
    let mut width = metrics.width;
    let height = metrics.height;
    let mut xmin = metrics.xmin;
    let ymin = metrics.ymin;
    let mut advance_width = metrics.advance_width;
    let mut out_bitmap = bitmap;

    if synth_bold && width > 0 && height > 0 {
        let extra = (font_size * 0.045).round().clamp(1.0, 4.0) as usize;
        let new_w = width + extra;
        let mut bold_buf = vec![0u8; new_w * height];
        for row in 0..height {
            for col in 0..width {
                let cov = out_bitmap[row * width + col];
                if cov == 0 {
                    continue;
                }
                for dx in 0..=extra {
                    let dst = &mut bold_buf[row * new_w + col + dx];
                    if cov > *dst {
                        *dst = cov;
                    }
                }
            }
        }
        width = new_w;
        out_bitmap = bold_buf;
        advance_width += extra as f32 * 0.65;
    }

    if synth_italic && width > 0 && height > 0 {
        const SHEAR: f32 = 0.21;
        let mut min_dx = i32::MAX;
        let mut max_dx = i32::MIN;
        for row in 0..height {
            let y_above_baseline = (ymin + height as i32 - 1) - row as i32;
            let dx = (y_above_baseline as f32 * SHEAR).round() as i32;
            min_dx = min_dx.min(dx);
            max_dx = max_dx.max(dx);
        }
        let span = (max_dx - min_dx).max(0) as usize;
        let new_w = width + span;
        let mut italic_buf = vec![0u8; new_w * height];
        for row in 0..height {
            let y_above_baseline = (ymin + height as i32 - 1) - row as i32;
            let dx = ((y_above_baseline as f32 * SHEAR).round() as i32 - min_dx) as usize;
            for col in 0..width {
                let cov = out_bitmap[row * width + col];
                if cov > 0 {
                    let dst = &mut italic_buf[row * new_w + col + dx];
                    if cov > *dst {
                        *dst = cov;
                    }
                }
            }
        }
        xmin += min_dx;
        width = new_w;
        out_bitmap = italic_buf;
    }

    CachedGlyph {
        width,
        height,
        xmin,
        ymin,
        advance_width,
        bitmap: out_bitmap,
    }
}

fn parse_fontdue_face(face: &FontFaceData) -> Option<Font> {
    Font::from_bytes(
        face.bytes.as_ref().as_slice(),
        FontSettings {
            collection_index: face.index,
            ..FontSettings::default()
        },
    )
    .ok()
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

fn load_fallback_font() -> (Option<Font>, String) {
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
        assert_eq!(&buf[0..4], &[0, 0, 0, 0]);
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
        assert_eq!(FrameRenderer::effective_max_width_px(&base), 1728);
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                align: TextAlign::Center,
                ..base.clone()
            }),
            1728
        );
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                align: TextAlign::Right,
                ..base.clone()
            }),
            1728
        );
        assert_eq!(
            FrameRenderer::effective_max_width_px(&RenderSettings {
                max_width_pct: 50.0,
                ..base.clone()
            }),
            960
        );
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
        if renderer.regular.is_none() {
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

    #[test]
    fn auto_card_and_uniform_song_sizing_compute_expected_bounds() {
        let mut renderer = FrameRenderer::new();
        if renderer.regular.is_none() {
            return;
        }
        let short = StyledCard::plain(Card {
            label: None,
            lines: vec!["Holy".into()],
        });
        let long = StyledCard::plain(Card {
            label: None,
            lines: vec![
                "How great is our God sing with me how great is our God all will see how great is our God"
                    .into(),
                "The splendor of the King clothed in majesty let all the earth rejoice and sing His praises".into(),
            ],
        });
        let auto_settings = RenderSettings {
            sizing_mode: SizingMode::AutoCard,
            ..Default::default()
        };
        let short_px = renderer.resolve_font_size_for_card(&short, &auto_settings);
        let long_px = renderer.resolve_font_size_for_card(&long, &auto_settings);
        assert!(short_px > long_px, "short={short_px} should exceed long={long_px}");

        let uniform_px = renderer.compute_uniform_song_font_size(&[short, long], &auto_settings);
        assert!(uniform_px <= UNIFORM_SONG_MAX_SIZE);
        assert!(uniform_px >= UNIFORM_SONG_MIN_SIZE);
    }

    #[test]
    fn styled_underline_and_strikethrough_draw_visible_pixels() {
        let mut renderer = FrameRenderer::new();
        if renderer.regular.is_none() {
            return;
        }
        let text = "Grace";
        let card = StyledCard {
            card: Card {
                label: None,
                lines: vec![text.into()],
            },
            line_styles: vec![vec![
                CharStyle {
                    bold: true,
                    italic: true,
                    underline: true,
                    strikethrough: true,
                };
                text.len()
            ]],
            citation: None,
        };
        let mut buf = Vec::new();
        renderer.render_styled_card(Some(&card), &RenderSettings::default(), &mut buf);
        assert!(buf.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }

    #[test]
    fn full_view_centers_vertically_and_renders_citation_and_enforces_floor() {
        let mut renderer = FrameRenderer::new();
        if renderer.regular.is_none() {
            return;
        }
        let card = StyledCard::scripture(
            vec!["For God so loved the world, that he gave his only begotten Son, that whosoever believeth in him should not perish, but have everlasting life.".into()],
            "John 3:16 · KJV".into(),
            None,
        );
        let full_settings = RenderSettings {
            layout: DisplayLayout::FullView,
            sizing_mode: SizingMode::AutoCard,
            align: TextAlign::Center,
            ..Default::default()
        };
        let sz = renderer.resolve_font_size_for_card(&card, &full_settings);
        assert!(sz >= FULL_VIEW_MIN_FLOOR && sz <= FULL_VIEW_MAX_SIZE);

        let mut buf = Vec::new();
        renderer.render_styled_card(Some(&card), &full_settings, &mut buf);
        let mut min_y = FRAME_HEIGHT;
        let mut max_y = 0usize;
        for y in 0..FRAME_HEIGHT {
            let row = y * FRAME_WIDTH * 4;
            for x in 0..FRAME_WIDTH {
                if buf[row + x * 4 + 3] > 0 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(min_y < max_y);
        let cy = (min_y + max_y) as f32 * 0.5;
        assert!((cy - FRAME_HEIGHT as f32 * 0.5).abs() < 60.0, "cy={cy}");
    }
}

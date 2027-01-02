use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::renderer::{BackgroundMode, DisplayLayout, FRAME_HEIGHT, FRAME_WIDTH, FrameRenderer, RenderSettings, TextAlign};
use crate::sorter::StyledCard;
use crate::style::CharStyle;

use super::BeaconApp;
use super::theme::BeaconPalette;

/// Shared 16:9 Live Preview stage matching `FrameRenderer`'s `LowerThird` and `FullView`
/// layout, citation header/badge, background modes, and ON AIR tally border.
pub fn render_live_stage(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    renderer: &mut FrameRenderer,
    card: Option<&StyledCard>,
    settings: &RenderSettings,
    blanked: bool,
    tally_live: bool,
    has_native_italic: bool,
    has_native_bold: bool,
    max_height: f32,
) -> Rect {
    let avail_w = ui.available_width().max(180.0);
    let preview_h = (avail_w * 9.0 / 16.0).min(max_height).max(108.0);
    let preview_w = (preview_h * 16.0 / 9.0).min(avail_w);
    let pad_x = ((avail_w - preview_w) * 0.5).max(0.0);
    let (rect, _) = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if pad_x > 0.0 {
                ui.add_space(pad_x);
            }
            ui.allocate_exact_size(Vec2::new(preview_w, preview_h), egui::Sense::hover())
        })
        .inner;
    let painter = ui.painter_at(rect);

    match settings.background {
        BackgroundMode::Alpha | BackgroundMode::Solid { .. } => {
            painter.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(16, 18, 23));
            if matches!(settings.background, BackgroundMode::Alpha) {
                let step = 18.0;
                let grid_col = Color32::from_rgb(27, 30, 38);
                let mut x = rect.left() + step;
                while x < rect.right() {
                    painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, grid_col));
                    x += step;
                }
                let mut y = rect.top() + step;
                while y < rect.bottom() {
                    painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, grid_col));
                    y += step;
                }
            }
        }
        BackgroundMode::Chroma => {
            painter.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(255, 0, 255));
        }
    }

    let scale = preview_w / FRAME_WIDTH as f32;
    let safe_w = FrameRenderer::effective_max_width_px(settings) as f32 * scale;
    let center_x = rect.center().x;
    let (left_edge, right_edge) = match settings.layout {
        DisplayLayout::LowerThird => (
            rect.left() + (settings.margin_left as f32) * scale,
            rect.right() - (settings.margin_left as f32) * scale,
        ),
        DisplayLayout::FullView => (
            (center_x - safe_w * 0.5).max(rect.left() + 8.0),
            (center_x + safe_w * 0.5).min(rect.right() - 8.0),
        ),
    };
    let bottom_px = rect.bottom() - (settings.margin_bottom as f32) * scale;

    if !blanked
        && let Some(card) = card
        && !card.card.lines.is_empty()
    {
        let frame_font_px = renderer.resolve_font_size_for_card(card, settings);
        let lines = renderer.layout_styled_card_lines(card, settings);
        if !lines.is_empty() {
            let font_px = (frame_font_px * scale).max(7.5);
            let line_galleys: Vec<(Arc<egui::Galley>, Option<Arc<egui::Galley>>)> = lines
                .into_iter()
                .map(|(line, styles)| {
                    let main = build_preview_galley(ui, &line, &styles, font_px, has_native_italic, false);
                    let synth = if !has_native_bold && styles.iter().any(|s| s.bold) {
                        Some(build_preview_galley(ui, &line, &styles, font_px, has_native_italic, true))
                    } else {
                        None
                    };
                    (main, synth)
                })
                .collect();

            let mut max_w = line_galleys
                .iter()
                .map(|(g, _)| g.size().x)
                .fold(0.0f32, f32::max);
            let line_h = font_px * 1.28;
            let last_h = line_galleys.last().map_or(0.0, |(g, _)| g.size().y);
            let body_h = (line_galleys.len() as f32 - 1.0).max(0.0) * line_h + last_h;

            let cit_galley = card.citation.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|cit| {
                let csz = (FrameRenderer::citation_font_size(frame_font_px, settings.layout) * scale).max(7.0);
                let cit_color = Color32::from_rgb(160, 210, 255);
                let g = ui.painter().layout_no_wrap(
                    cit.to_string(),
                    egui::FontId::new(csz, egui::FontFamily::Name("lyric_bold".into())),
                    cit_color,
                );
                max_w = max_w.max(g.size().x);
                (g, (font_px * 0.35).max(3.5))
            });

            let cit_block_h = cit_galley.as_ref().map_or(0.0, |(g, gap)| g.size().y + *gap);
            let total_h = cit_block_h + body_h;
            let block_top = match settings.layout {
                DisplayLayout::LowerThird => bottom_px - total_h,
                DisplayLayout::FullView => rect.center().y - total_h * 0.5,
            };
            let body_top = block_top + cit_block_h;

            if let BackgroundMode::Solid { color, opacity } = settings.background {
                let pad_x = match settings.layout {
                    DisplayLayout::LowerThird => 28.0 * scale,
                    DisplayLayout::FullView => 56.0 * scale,
                };
                let pad_y = match settings.layout {
                    DisplayLayout::LowerThird => 18.0 * scale,
                    DisplayLayout::FullView => 40.0 * scale,
                };
                let box_left = match settings.align {
                    TextAlign::Left => left_edge - pad_x,
                    TextAlign::Center => center_x - max_w * 0.5 - pad_x,
                    TextAlign::Right => right_edge - max_w - pad_x,
                };
                let box_rect = Rect::from_min_size(
                    Pos2::new(box_left, block_top - pad_y),
                    Vec2::new(max_w + pad_x * 2.0, total_h + pad_y * 2.0),
                );
                let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                painter.rect_filled(
                    box_rect,
                    CornerRadius::same(if settings.layout == DisplayLayout::FullView { 8 } else { 4 }),
                    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], alpha),
                );
            }

            if let Some((cg, _)) = cit_galley {
                let cx = match settings.align {
                    TextAlign::Left => left_edge,
                    TextAlign::Center => center_x - cg.size().x * 0.5,
                    TextAlign::Right => right_edge - cg.size().x,
                };
                painter.galley(Pos2::new(cx, block_top), cg, Color32::WHITE);
            }

            for (idx, (galley, synth_bold)) in line_galleys.into_iter().enumerate() {
                let x = match settings.align {
                    TextAlign::Left => left_edge,
                    TextAlign::Center => center_x - galley.size().x * 0.5,
                    TextAlign::Right => right_edge - galley.size().x,
                };
                let y = body_top + idx as f32 * line_h;
                painter.galley(Pos2::new(x, y), galley, Color32::WHITE);
                if let Some(bg) = synth_bold {
                    let dx = (font_px * 0.045).clamp(0.5, 1.4);
                    painter.galley(Pos2::new(x + dx, y), bg, Color32::WHITE);
                }
            }
        }
    } else if blanked {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "OUTPUT BLANKED",
            egui::FontId::proportional(13.0),
            p.text_muted,
        );
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "READY FOR OUTPUT",
            egui::FontId::proportional(12.0),
            p.text_muted,
        );
    }

    // Outer frame border + ON AIR tally glow
    let stroke = if tally_live && !blanked {
        Stroke::new(2.2, p.danger)
    } else {
        Stroke::new(1.0, p.hairline)
    };
    painter.rect_stroke(rect, CornerRadius::same(10), stroke, egui::StrokeKind::Inside);

    // Subtle layout pill tag in top-left of monitor
    let tag_rect = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(78.0, 18.0));
    painter.rect_filled(
        tag_rect,
        CornerRadius::same(9),
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    );
    painter.text(
        tag_rect.center(),
        egui::Align2::CENTER_CENTER,
        settings.layout.label(),
        egui::FontId::proportional(10.0),
        Color32::from_rgb(225, 228, 235),
    );

    if tally_live && !blanked {
        let live_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 62.0, rect.top() + 8.0),
            Vec2::new(54.0, 18.0),
        );
        painter.rect_filled(live_rect, CornerRadius::same(9), p.danger);
        painter.text(
            live_rect.center(),
            egui::Align2::CENTER_CENTER,
            "ON AIR",
            egui::FontId::proportional(10.0),
            Color32::WHITE,
        );
    }

    rect
}

/// Draw a miniature 16:9 ProPresenter-style thumbnail card inside Grid View.
#[allow(clippy::too_many_arguments)]
pub fn paint_mini_slide_thumb(
    painter: &egui::Painter,
    rect: Rect,
    card: &StyledCard,
    header_label: &str,
    is_live: bool,
    hovered: bool,
    section_color: Color32,
    p: &BeaconPalette,
) {
    let bg = if is_live {
        Color32::from_rgb(24, 20, 22)
    } else if hovered {
        p.surface_hover
    } else {
        p.recessed
    };
    let border = if is_live {
        Stroke::new(2.0, p.danger)
    } else if hovered {
        Stroke::new(1.5, p.accent)
    } else {
        Stroke::new(1.0, p.hairline)
    };
    painter.rect(rect, CornerRadius::same(10), bg, border, egui::StrokeKind::Inside);

    // Top section color stripe (24px tall)
    let stripe = Rect::from_min_max(
        rect.min + Vec2::new(1.0, 1.0),
        Pos2::new(rect.right() - 1.0, rect.top() + 24.0),
    );
    painter.rect_filled(
        stripe,
        CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        },
        section_color.linear_multiply(if is_live { 0.85 } else { 0.34 }),
    );

    // Header label on left of stripe
    let max_hdr_w = if is_live {
        (stripe.width() - 54.0).max(40.0)
    } else {
        (stripe.width() - 16.0).max(40.0)
    };
    let hdr_clip = Rect::from_min_size(
        Pos2::new(stripe.left() + 8.0, stripe.top()),
        Vec2::new(max_hdr_w, stripe.height()),
    );
    painter.with_clip_rect(hdr_clip).text(
        Pos2::new(stripe.left() + 8.0, stripe.center().y),
        egui::Align2::LEFT_CENTER,
        header_label,
        egui::FontId::proportional(10.5),
        Color32::WHITE,
    );

    // Compact LIVE pill on right when active
    if is_live {
        let live_pill = Rect::from_center_size(
            Pos2::new(stripe.right() - 24.0, stripe.center().y),
            Vec2::new(36.0, 14.0),
        );
        painter.rect_filled(live_pill, CornerRadius::same(7), p.danger);
        painter.text(
            live_pill.center(),
            egui::Align2::CENTER_CENTER,
            "LIVE",
            egui::FontId::proportional(8.5),
            Color32::WHITE,
        );
    }

    // Lyric body area: vertically center only when text fits; otherwise top-align so line 1 never clips.
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.top() + 30.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 8.0),
    );
    if text_rect.width() <= 4.0 || text_rect.height() <= 4.0 {
        return;
    }
    let body = card.card.lines.join("\n");
    let galley = painter.layout(
        body,
        egui::FontId::proportional(11.5),
        Color32::from_rgb(240, 242, 246),
        text_rect.width(),
    );
    let y = if galley.size().y <= text_rect.height() {
        text_rect.center().y - galley.size().y * 0.5
    } else {
        text_rect.top()
    };
    let x = (text_rect.center().x - galley.size().x * 0.5).max(text_rect.left());
    painter
        .with_clip_rect(text_rect)
        .galley(Pos2::new(x, y), galley, Color32::WHITE);
}

#[allow(dead_code)]
fn _unused_height_const() -> usize {
    FRAME_HEIGHT
}

fn build_preview_galley(
    ui: &egui::Ui,
    line: &str,
    styles: &[CharStyle],
    font_px: f32,
    has_native_italic: bool,
    bold_only_pass: bool,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let deco_w = (font_px * 0.055).max(1.0);

    let mut iter = line.char_indices().enumerate();
    if let Some((_, (first_byte, _))) = iter.next() {
        let mut run_start = first_byte;
        let mut run_style = styles.first().copied().unwrap_or_default();

        for (char_idx, (byte_idx, _)) in iter {
            let st = styles.get(char_idx).copied().unwrap_or_default();
            if st != run_style {
                append_preview_run(
                    &mut job,
                    &line[run_start..byte_idx],
                    run_style,
                    font_px,
                    deco_w,
                    has_native_italic,
                    bold_only_pass,
                );
                run_start = byte_idx;
                run_style = st;
            }
        }
        append_preview_run(
            &mut job,
            &line[run_start..],
            run_style,
            font_px,
            deco_w,
            has_native_italic,
            bold_only_pass,
        );
    }

    ui.fonts_mut(|f| f.layout_job(job))
}

fn append_preview_run(
    job: &mut egui::text::LayoutJob,
    slice: &str,
    style: CharStyle,
    font_px: f32,
    deco_w: f32,
    has_native_italic: bool,
    bold_only_pass: bool,
) {
    let color = if bold_only_pass && !style.bold {
        Color32::TRANSPARENT
    } else {
        Color32::WHITE
    };
    let deco_stroke = Stroke::new(deco_w, color);

    job.append(
        slice,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::new(font_px, BeaconApp::font_family_for_style(style)),
            color,
            italics: style.italic && !has_native_italic,
            underline: if !bold_only_pass && style.underline {
                deco_stroke
            } else {
                Stroke::NONE
            },
            strikethrough: if !bold_only_pass && style.strikethrough {
                deco_stroke
            } else {
                Stroke::NONE
            },
            ..Default::default()
        },
    );
}

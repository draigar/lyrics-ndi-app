use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Margin, Stroke, Vec2};
use iconcore_hugeicons::iconcore_types::IconSpec;

use crate::config::UiTheme;
use crate::icons;

/// Obsidian Studio (Dark) and Warm Daylight (Light) color palette anchored in Broadcast Orange.
#[derive(Debug, Clone, Copy)]
pub struct BeaconPalette {
    pub is_dark: bool,
    pub canvas: Color32,
    pub surface: Color32,
    pub surface_elevated: Color32,
    pub surface_hover: Color32,
    pub recessed: Color32,
    pub track: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_active: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub amber: Color32,
    pub amber_soft: Color32,
    pub teal: Color32,
    pub shadow: Color32,
}

impl BeaconPalette {
    pub fn for_theme(theme: UiTheme) -> Self {
        match theme {
            UiTheme::DarkStudio => Self {
                is_dark: true,
                canvas: Color32::from_rgb(13, 14, 17),           // #0D0E11
                surface: Color32::from_rgb(22, 24, 29),          // #16181D
                surface_elevated: Color32::from_rgb(30, 33, 40), // #1E2128
                surface_hover: Color32::from_rgb(39, 43, 53),    // #272B35
                recessed: Color32::from_rgb(16, 17, 21),         // #101115
                track: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                hairline_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                text_primary: Color32::from_rgb(244, 245, 247),
                text_secondary: Color32::from_rgb(161, 167, 181),
                text_muted: Color32::from_rgb(107, 114, 128),
                accent: Color32::from_rgb(249, 115, 22),         // #F97316
                accent_hover: Color32::from_rgb(251, 146, 60),   // #FB923C
                accent_active: Color32::from_rgb(234, 88, 12),   // #EA580C
                accent_soft: Color32::from_rgba_unmultiplied(249, 115, 22, 38),
                accent_border: Color32::from_rgba_unmultiplied(249, 115, 22, 110),
                success: Color32::from_rgb(34, 197, 94),
                success_soft: Color32::from_rgba_unmultiplied(34, 197, 94, 34),
                danger: Color32::from_rgb(239, 68, 68),
                danger_soft: Color32::from_rgba_unmultiplied(239, 68, 68, 38),
                warning: Color32::from_rgb(234, 179, 8),
                warning_soft: Color32::from_rgba_unmultiplied(234, 179, 8, 34),
                amber: Color32::from_rgb(245, 158, 11),
                amber_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 36),
                teal: Color32::from_rgb(20, 184, 166),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
            },
            UiTheme::LightGlass => Self {
                is_dark: false,
                canvas: Color32::from_rgb(245, 245, 244),        // #F5F5F4
                surface: Color32::from_rgb(255, 255, 255),       // #FFFFFF
                surface_elevated: Color32::from_rgb(243, 244, 246), // #F3F4F6
                surface_hover: Color32::from_rgb(229, 231, 235), // #E5E7EB
                recessed: Color32::from_rgb(236, 238, 241),      // #ECEEF1
                track: Color32::from_rgba_unmultiplied(0, 0, 0, 15),
                hairline: Color32::from_rgba_unmultiplied(0, 0, 0, 24),
                hairline_strong: Color32::from_rgba_unmultiplied(0, 0, 0, 40),
                text_primary: Color32::from_rgb(17, 19, 24),
                text_secondary: Color32::from_rgb(75, 85, 99),
                text_muted: Color32::from_rgb(139, 146, 160),
                accent: Color32::from_rgb(234, 88, 12),          // #EA580C
                accent_hover: Color32::from_rgb(249, 115, 22),   // #F97316
                accent_active: Color32::from_rgb(194, 65, 12),   // #C2410C
                accent_soft: Color32::from_rgba_unmultiplied(234, 88, 12, 26),
                accent_border: Color32::from_rgba_unmultiplied(234, 88, 12, 95),
                success: Color32::from_rgb(22, 163, 74),
                success_soft: Color32::from_rgba_unmultiplied(22, 163, 74, 26),
                danger: Color32::from_rgb(220, 38, 38),
                danger_soft: Color32::from_rgba_unmultiplied(220, 38, 38, 26),
                warning: Color32::from_rgb(202, 138, 4),
                warning_soft: Color32::from_rgba_unmultiplied(202, 138, 4, 26),
                amber: Color32::from_rgb(217, 119, 6),
                amber_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 26),
                teal: Color32::from_rgb(13, 148, 136),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 36),
            },
        }
    }
}

/// Apply Beacon Studio spacing, typography radii, and orange accent visuals to the egui context.
pub fn apply_theme(ctx: &egui::Context, theme: UiTheme) {
    let p = BeaconPalette::for_theme(theme);
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = p.canvas;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.recessed;
    visuals.faint_bg_color = p.surface;
    visuals.hyperlink_color = p.accent;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_stroke = Stroke::new(1.0, p.hairline_strong);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);

    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.hairline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.surface_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.track;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = p.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = p.surface_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.interact_size = Vec2::new(36.0, 28.0);
    style.spacing.scroll.bar_width = 6.0;
    ctx.set_global_style(style);
}

/// Broadcast-inspired section color coding anchored around Orange/Amber.
pub fn section_badge_color(label: Option<&str>, p: &BeaconPalette) -> Color32 {
    let lower = label.unwrap_or("").to_ascii_lowercase();
    if lower.contains("chorus") {
        if lower.contains("pre") {
            p.teal
        } else {
            p.amber
        }
    } else if lower.contains("bridge") {
        Color32::from_rgb(244, 63, 94) // Rose
    } else if lower.contains("tag") || lower.contains("outro") || lower.contains("ending") {
        Color32::from_rgb(236, 72, 153)
    } else if lower.contains("intro") || lower.contains("interlude") || lower.contains("vamp") {
        p.success
    } else if lower.contains("scripture") {
        p.accent
    } else if lower.contains("verse") || lower.starts_with('v') {
        p.accent
    } else {
        p.text_muted
    }
}

/// Center a top-down column with a maximum width inside any container.
/// Explicitly enforces `Layout::top_down` so parent horizontal layouts never leak inward.
pub fn centered_column<R>(
    ui: &mut egui::Ui,
    max_width: f32,
    pad_x: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let avail_w = ui.available_width().max(1.0);
    let content_w = (avail_w - pad_x * 2.0).min(max_width).max(1.0);
    let side = ((avail_w - content_w) * 0.5).max(0.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if side > 0.0 {
            ui.add_space(side);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(content_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(content_w);
                add_contents(ui)
            },
        )
        .inner
    })
    .inner
}

/// Two equal-width top-down columns when wide enough, stacked vertically when narrower.
pub fn responsive_two_col(
    ui: &mut egui::Ui,
    breakpoint_w: f32,
    gap: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    let avail_w = ui.available_width().max(1.0);
    if avail_w >= breakpoint_w {
        let col_w = ((avail_w - gap) * 0.5).max(1.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(col_w);
                    left(ui);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(col_w);
                    right(ui);
                },
            );
        });
    } else {
        ui.vertical(|ui| {
            ui.set_width(avail_w);
            left(ui);
            ui.add_space(gap);
            right(ui);
        });
    }
}

/// Variant of `responsive_two_col` that threads a single mutable state reference through
/// both columns sequentially, avoiding disjoint-closure borrow conflicts on `self`.
pub fn responsive_two_col_mut<T>(
    ui: &mut egui::Ui,
    state: &mut T,
    breakpoint_w: f32,
    gap: f32,
    left: impl FnOnce(&mut T, &mut egui::Ui),
    right: impl FnOnce(&mut T, &mut egui::Ui),
) {
    let avail_w = ui.available_width().max(1.0);
    if avail_w >= breakpoint_w {
        let col_w = ((avail_w - gap) * 0.5).max(1.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(col_w);
                    left(state, ui);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(col_w);
                    right(state, ui);
                },
            );
        });
    } else {
        ui.vertical(|ui| {
            ui.set_width(avail_w);
            left(state, ui);
            ui.add_space(gap);
            right(state, ui);
        });
    }
}

/// Primary workspace split: side-by-side top-down panes when wide, stacked scroll view when narrow.
/// Passes a height hint (`f32`) to each pane closure and threads `state` sequentially.
#[allow(clippy::too_many_arguments)]
pub fn responsive_split<T>(
    ui: &mut egui::Ui,
    state: &mut T,
    breakpoint_w: f32,
    right_ratio: f32,
    right_min: f32,
    right_max: f32,
    gap: f32,
    left: impl FnOnce(&mut T, &mut egui::Ui, f32),
    right: impl FnOnce(&mut T, &mut egui::Ui, f32),
) {
    let avail_w = ui.available_width().max(1.0);
    let avail_h = ui.available_height().max(1.0);
    if avail_w >= breakpoint_w {
        let right_w = (avail_w * right_ratio)
            .clamp(right_min, right_max)
            .min(avail_w * 0.48);
        let left_w = (avail_w - right_w - gap).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    ui.set_min_height(avail_h);
                    left(state, ui, avail_h);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    ui.set_min_height(avail_h);
                    right(state, ui, avail_h);
                },
            );
        });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("responsive_split_stack_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                left(state, ui, 420.0);
                ui.add_space(gap);
                right(state, ui, 360.0);
                ui.add_space(8.0);
            });
    }
}

/// Elevated studio card container that expands cleanly to fill its parent width.
pub fn surface_card<R>(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(padding))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(1.0));
            add_contents(ui)
        })
}

/// Recessed interior well for logs, transcripts, status summaries, and input groups.
pub fn recessed_box<R>(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(p.recessed)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(padding))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(1.0));
            add_contents(ui)
        })
}

/// Subtle pill badge showing a status dot + label.
pub fn status_pill(ui: &mut egui::Ui, dot: Color32, text: &str, bg: Color32, fg: Color32) {
    status_pill_bordered(ui, dot, text, bg, fg, dot.linear_multiply(0.35));
}

/// Status pill with an explicit stroke color (used for active stepper/filter pills).
pub fn status_pill_bordered(
    ui: &mut egui::Ui,
    dot: Color32,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
) {
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.2, dot);
                ui.label(egui::RichText::new(text).size(11.5).strong().color(fg));
            });
        });
}

/// Muted keyboard shortcut keycap hint (e.g. `Space`, `Esc`, `⌘1`).
pub fn shortcut_cap(ui: &mut egui::Ui, p: &BeaconPalette, key: &str) {
    egui::Frame::new()
        .fill(p.track)
        .stroke(Stroke::new(1.0, p.hairline))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(key).size(10.5).color(p.text_secondary));
        });
}

/// Primary Broadcast Orange action button.
pub fn primary_button(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    icon: Option<&IconSpec>,
    label: &str,
    min_width: f32,
) -> egui::Response {
    filled_button(
        ui,
        p.accent,
        p.accent_hover,
        p.accent_active,
        Color32::WHITE,
        icon,
        label,
        min_width,
        32.0,
    )
}

/// Crimson danger action button (used for active BLANKED state and destructive alerts).
pub fn danger_button(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    icon: Option<&IconSpec>,
    label: &str,
    min_width: f32,
) -> egui::Response {
    let hover = Color32::from_rgb(
        (p.danger.r() as u16 + 16).min(255) as u8,
        (p.danger.g() as u16 + 16).min(255) as u8,
        (p.danger.b() as u16 + 16).min(255) as u8,
    );
    let active = p.danger.linear_multiply(0.85);
    filled_button(
        ui,
        p.danger,
        hover,
        active,
        Color32::WHITE,
        icon,
        label,
        min_width,
        30.0,
    )
}

#[allow(clippy::too_many_arguments)]
fn filled_button(
    ui: &mut egui::Ui,
    base: Color32,
    hover: Color32,
    active: Color32,
    fg: Color32,
    icon: Option<&IconSpec>,
    label: &str,
    min_width: f32,
    height: f32,
) -> egui::Response {
    let icon_sz = if icon.is_some() { 15.0 } else { 0.0 };
    let gap = if icon.is_some() { 6.0 } else { 0.0 };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.5),
        fg,
    );
    let desired = Vec2::new(
        (galley.size().x + icon_sz + gap + 26.0).max(min_width),
        height,
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.is_pointer_button_down_on() {
            active
        } else if resp.hovered() {
            hover
        } else {
            base
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        let content_w = icon_sz + gap + galley.size().x;
        let start_x = rect.center().x - content_w * 0.5;
        if let Some(ic) = icon {
            let ic_rect = egui::Rect::from_center_size(
                egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
                Vec2::splat(icon_sz),
            );
            icons::paint_icon(ui.painter(), ic_rect, ic, fg);
        }
        let tx = start_x + icon_sz + gap;
        let ty = rect.center().y - galley.size().y * 0.5;
        ui.painter().galley(egui::pos2(tx, ty), galley, fg);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Secondary subtle elevated button with orange hover border.
pub fn secondary_button(
    ui: &mut egui::Ui,
    p: &BeaconPalette,
    icon: Option<&IconSpec>,
    label: &str,
) -> egui::Response {
    let icon_sz = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() { 5.0 } else { 0.0 };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.5),
        p.text_primary,
    );
    let desired = Vec2::new(galley.size().x + icon_sz + gap + 22.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            p.surface_hover
        } else {
            p.surface_elevated
        };
        let border = if resp.hovered() {
            p.accent_border
        } else {
            p.hairline
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let content_w = icon_sz + gap + galley.size().x;
        let start_x = rect.center().x - content_w * 0.5;
        if let Some(ic) = icon {
            let ic_rect = egui::Rect::from_center_size(
                egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
                Vec2::splat(icon_sz),
            );
            icons::paint_icon(ui.painter(), ic_rect, ic, p.text_primary);
        }
        let tx = start_x + icon_sz + gap;
        let ty = rect.center().y - galley.size().y * 0.5;
        ui.painter()
            .galley(egui::pos2(tx, ty), galley, p.text_primary);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Neutral segmented control with smooth animated sliding pill thumb and orange active border.
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    p: &BeaconPalette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    segmented_control_impl(ui, id_salt, p, current, options, false)
}

/// Accent segmented control where the active sliding pill fills with solid Broadcast Orange.
pub fn accent_segmented_control<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    p: &BeaconPalette,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    segmented_control_impl(ui, id_salt, p, current, options, true)
}

fn segmented_control_impl<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    p: &BeaconPalette,
    current: &mut T,
    options: &[(T, &str)],
    solid_accent: bool,
) -> bool {
    let mut changed = false;
    let h = 29.0;
    let pad = 3.0;
    let font = egui::FontId::proportional(12.0);

    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            let g = ui
                .painter()
                .layout_no_wrap((*label).to_string(), font.clone(), p.text_primary);
            (g.size().x + 22.0).max(54.0)
        })
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + pad * 2.0;

    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), egui::Sense::hover());
    ui.painter().rect(
        track_rect,
        CornerRadius::same(8),
        p.track,
        Stroke::new(1.0, p.hairline),
        egui::StrokeKind::Inside,
    );

    let active_idx = options
        .iter()
        .position(|(v, _)| *v == *current)
        .unwrap_or(0);

    let mut x = track_rect.left() + pad;
    let mut seg_rects = Vec::with_capacity(options.len());
    for &w in &widths {
        seg_rects.push(egui::Rect::from_min_size(
            egui::pos2(x, track_rect.top() + pad),
            Vec2::new(w, h - pad * 2.0),
        ));
        x += w;
    }

    let target = seg_rects[active_idx];
    let anim_x = ui.ctx().animate_value_with_time(
        ui.make_persistent_id((id_salt, "x")),
        target.left(),
        0.14,
    );
    let anim_w = ui.ctx().animate_value_with_time(
        ui.make_persistent_id((id_salt, "w")),
        target.width(),
        0.14,
    );
    let thumb_rect = egui::Rect::from_min_size(
        egui::pos2(anim_x, target.top()),
        Vec2::new(anim_w, target.height()),
    );
    let (thumb_fill, thumb_stroke) = if solid_accent {
        (p.accent, Stroke::NONE)
    } else if p.is_dark {
        (p.surface_elevated, Stroke::new(1.0, p.accent_border))
    } else {
        (Color32::WHITE, Stroke::new(1.0, p.accent_border))
    };
    ui.painter().rect(
        thumb_rect,
        CornerRadius::same(6),
        thumb_fill,
        thumb_stroke,
        egui::StrokeKind::Inside,
    );

    for (i, (val, label)) in options.iter().enumerate() {
        let r = seg_rects[i];
        let resp = ui
            .interact(r, ui.make_persistent_id((id_salt, i)), egui::Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *current != *val {
            *current = *val;
            changed = true;
        }
        let color = if i == active_idx {
            if solid_accent {
                Color32::WHITE
            } else {
                p.text_primary
            }
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            font.clone(),
            color,
        );
    }

    changed
}

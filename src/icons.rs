use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, epaint};
use iconcore_hugeicons::iconcore_types::{IconSpec, Paint, PathCmd, ShapeKind};

/// Paint an `iconcore_hugeicons::IconSpec` vector icon centered inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: &IconSpec, color: Color32) {
    let vb = icon.view_box;
    if vb.width <= 0.0 || vb.height <= 0.0 {
        return;
    }

    let scale = (rect.width() / vb.width).min(rect.height() / vb.height);
    let offset = rect.center() - Vec2::new(vb.width * scale * 0.5, vb.height * scale * 0.5);
    let map = |x: f32, y: f32| -> Pos2 {
        Pos2::new(
            offset.x + (x - vb.min_x) * scale,
            offset.y + (y - vb.min_y) * scale,
        )
    };

    for shape in icon.shapes {
        let fill_paint = shape.style.fill.unwrap_or(icon.defaults.fill);
        let stroke_paint = shape.style.stroke.unwrap_or(icon.defaults.stroke);
        let stroke_w = shape
            .style
            .stroke_width
            .unwrap_or(icon.defaults.stroke_width)
            * scale;
        let opacity = shape.style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
        let tinted = color.linear_multiply(opacity);

        let fill = match fill_paint {
            Paint::CurrentColor => tinted,
            Paint::None => Color32::TRANSPARENT,
        };
        let stroke = match stroke_paint {
            Paint::CurrentColor if stroke_w > 0.0 => Stroke::new(stroke_w.max(1.0), tinted),
            _ => Stroke::NONE,
        };

        match shape.kind {
            ShapeKind::Path { cmds, .. } => {
                paint_path_cmds(painter, cmds, &map, fill, stroke);
            }
            ShapeKind::Circle { cx, cy, r } => {
                let c = map(cx, cy);
                let radius = r * scale;
                if fill != Color32::TRANSPARENT {
                    painter.circle_filled(c, radius, fill);
                }
                if stroke != Stroke::NONE {
                    painter.circle_stroke(c, radius, stroke);
                }
            }
            ShapeKind::Ellipse { cx, cy, rx, ry } => {
                let mut pts = Vec::with_capacity(24);
                for i in 0..24 {
                    let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                    pts.push(map(cx + rx * a.cos(), cy + ry * a.sin()));
                }
                painter.add(epaint::PathShape {
                    points: pts,
                    closed: true,
                    fill,
                    stroke: stroke.into(),
                });
            }
            ShapeKind::Rect {
                x,
                y,
                width,
                height,
                rx,
                ry,
            } => {
                let r = Rect::from_min_size(map(x, y), Vec2::new(width * scale, height * scale));
                let rounding = (rx.max(ry) * scale).max(0.0);
                if fill != Color32::TRANSPARENT {
                    painter.rect_filled(r, rounding, fill);
                }
                if stroke != Stroke::NONE {
                    painter.rect_stroke(r, rounding, stroke, egui::StrokeKind::Middle);
                }
            }
            ShapeKind::Line { x1, y1, x2, y2 } => {
                if stroke != Stroke::NONE {
                    painter.line_segment([map(x1, y1), map(x2, y2)], stroke);
                }
            }
            ShapeKind::Polyline(points) => {
                let pts: Vec<Pos2> = points.iter().map(|&(x, y)| map(x, y)).collect();
                painter.add(epaint::PathShape {
                    points: pts,
                    closed: false,
                    fill,
                    stroke: stroke.into(),
                });
            }
            ShapeKind::Polygon(points) => {
                let pts: Vec<Pos2> = points.iter().map(|&(x, y)| map(x, y)).collect();
                painter.add(epaint::PathShape {
                    points: pts,
                    closed: true,
                    fill,
                    stroke: stroke.into(),
                });
            }
        }
    }
}

fn paint_path_cmds(
    painter: &egui::Painter,
    cmds: &[PathCmd],
    map: &dyn Fn(f32, f32) -> Pos2,
    fill: Color32,
    stroke: Stroke,
) {
    let mut subpaths: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let mut current: Vec<Pos2> = Vec::new();
    let mut cur_xy = (0.0f32, 0.0f32);
    let mut start_xy = (0.0f32, 0.0f32);

    for &cmd in cmds {
        match cmd {
            PathCmd::MoveTo { x, y } => {
                if !current.is_empty() {
                    subpaths.push((std::mem::take(&mut current), false));
                }
                cur_xy = (x, y);
                start_xy = (x, y);
                current.push(map(x, y));
            }
            PathCmd::LineTo { x, y } => {
                cur_xy = (x, y);
                current.push(map(x, y));
            }
            PathCmd::QuadTo { x1, y1, x, y } => {
                let (x0, y0) = cur_xy;
                const STEPS: usize = 8;
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let mt = 1.0 - t;
                    let px = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x;
                    let py = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y;
                    current.push(map(px, py));
                }
                cur_xy = (x, y);
            }
            PathCmd::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let (x0, y0) = cur_xy;
                const STEPS: usize = 10;
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let mt = 1.0 - t;
                    let mt2 = mt * mt;
                    let t2 = t * t;
                    let px = mt2 * mt * x0 + 3.0 * mt2 * t * x1 + 3.0 * mt * t2 * x2 + t2 * t * x;
                    let py = mt2 * mt * y0 + 3.0 * mt2 * t * y1 + 3.0 * mt * t2 * y2 + t2 * t * y;
                    current.push(map(px, py));
                }
                cur_xy = (x, y);
            }
            PathCmd::Close => {
                if !current.is_empty() {
                    subpaths.push((std::mem::take(&mut current), true));
                }
                cur_xy = start_xy;
            }
        }
    }

    if !current.is_empty() {
        subpaths.push((current, false));
    }

    for (points, closed) in subpaths {
        if points.len() < 2 {
            continue;
        }
        painter.add(epaint::PathShape {
            points,
            closed,
            fill: if closed { fill } else { Color32::TRANSPARENT },
            stroke: stroke.into(),
        });
    }
}

/// Allocate and paint an inline Hugeicon of `size` logical pixels.
pub fn inline_icon(ui: &mut egui::Ui, icon: &IconSpec, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

/// Button with a Hugeicon rendered cleanly on the left of its label.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: &IconSpec,
    label: &str,
    min_size: Option<Vec2>,
) -> egui::Response {
    let icon_sz = 15.0;
    let gap = 6.0;
    let pad = ui.spacing().button_padding;
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font_id,
        ui.visuals().text_color(),
    );
    let mut desired = Vec2::new(
        pad.x * 2.0 + icon_sz + gap + galley.size().x,
        (pad.y * 2.0 + galley.size().y.max(icon_sz)).max(24.0),
    );
    if let Some(m) = min_size {
        desired.x = desired.x.max(m.x);
        desired.y = desired.y.max(m.y);
    }

    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        ui.painter().rect(
            rect.expand(visuals.expansion),
            visuals.corner_radius,
            visuals.bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Middle,
        );

        let content_w = icon_sz + gap + galley.size().x;
        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        let fg = visuals.text_color();
        paint_icon(ui.painter(), icon_rect, icon, fg);

        let text_pos = Pos2::new(
            start_x + icon_sz + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Selectable tab/pill with a Hugeicon rendered beside the label.
pub fn icon_selectable(
    ui: &mut egui::Ui,
    selected: bool,
    icon: &IconSpec,
    label: &str,
) -> egui::Response {
    let icon_sz = 15.0;
    let gap = 6.0;
    let pad = ui.spacing().button_padding;
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let fg = if selected {
        Color32::WHITE
    } else {
        ui.visuals().text_color()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, fg);
    let desired = Vec2::new(
        pad.x * 2.0 + icon_sz + gap + galley.size().x,
        (pad.y * 2.0 + galley.size().y.max(icon_sz)).max(24.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&resp, selected);
        if selected || resp.hovered() || resp.has_focus() {
            ui.painter().rect(
                rect.expand(visuals.expansion),
                visuals.corner_radius,
                visuals.bg_fill,
                visuals.bg_stroke,
                egui::StrokeKind::Middle,
            );
        }
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad.x, rect.center().y - icon_sz * 0.5),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, icon, fg);
        let text_pos = Pos2::new(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Compact icon-only toggle button with a Hugeicon centered inside and a hover tooltip.
pub fn icon_toggle(
    ui: &mut egui::Ui,
    selected: bool,
    icon: &IconSpec,
    tooltip: &str,
) -> egui::Response {
    let desired = Vec2::new(26.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&resp, selected);
        if selected || resp.hovered() || resp.has_focus() {
            ui.painter().rect(
                rect.expand(visuals.expansion),
                visuals.corner_radius,
                visuals.bg_fill,
                visuals.bg_stroke,
                egui::StrokeKind::Middle,
            );
        }
        let fg = if selected {
            Color32::WHITE
        } else {
            visuals.text_color()
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
        paint_icon(ui.painter(), icon_rect, icon, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2, epaint};

use super::theme::BeaconPalette;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Default,
    Success,
    Error,
    Warning,
    Info,
    Loading,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastActionTag {
    RestoreBlank,
    UndoScriptureRelease,
    OpenSetup,
    OpenQueue,
    Dismiss,
}

#[derive(Debug, Clone)]
pub struct ToastAction {
    pub label: String,
    pub tag: ToastActionTag,
}

#[derive(Debug, Clone)]
struct ToastEntry {
    id: u64,
    kind: ToastKind,
    title: String,
    description: Option<String>,
    action: Option<ToastAction>,
    created_at: Instant,
    duration: Option<Duration>,
    elapsed_paused: Duration,
    last_tick: Instant,
    hovered: bool,
    dismissing: bool,
    dismiss_started: Option<Instant>,
    /// Smooth 0..1 morph from compact circular-pill into expanded gooey blob card.
    morph_t: f32,
}

/// Pure-Rust native adaptation of `goey-toast` (`pill -> gooey blob -> pill`).
/// Features spring-smoothed expansion, an organic curved bridge linking the status icon orb
/// and body card, hover-to-pause progress bar, in-place morph updates (`loading -> success/error`),
/// and clickable inline action buttons.
#[derive(Debug, Default)]
pub struct ToastManager {
    entries: Vec<ToastEntry>,
    next_id: u64,
}

#[allow(dead_code)]
impl ToastManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        description: Option<String>,
        duration_ms: Option<u64>,
        action: Option<ToastAction>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let now = Instant::now();
        let dur = match (kind, duration_ms) {
            (ToastKind::Loading, None) => None,
            (_, Some(ms)) => Some(Duration::from_millis(ms)),
            (_, None) => Some(Duration::from_millis(3800)),
        };
        // Keep stack crisp and bounded (max 4 visible toasts)
        if self.entries.len() >= 4 {
            self.entries.remove(0);
        }
        self.entries.push(ToastEntry {
            id,
            kind,
            title: title.into(),
            description,
            action,
            created_at: now,
            duration: dur,
            elapsed_paused: Duration::ZERO,
            last_tick: now,
            hovered: false,
            dismissing: false,
            dismiss_started: None,
            morph_t: 0.0,
        });
        id
    }

    pub fn success(&mut self, title: impl Into<String>, desc: Option<String>) -> u64 {
        self.push(ToastKind::Success, title, desc, Some(3400), None)
    }

    pub fn error(&mut self, title: impl Into<String>, desc: Option<String>) -> u64 {
        self.push(ToastKind::Error, title, desc, Some(5200), None)
    }

    pub fn warning(&mut self, title: impl Into<String>, desc: Option<String>) -> u64 {
        self.push(ToastKind::Warning, title, desc, Some(4200), None)
    }

    pub fn info(&mut self, title: impl Into<String>, desc: Option<String>) -> u64 {
        self.push(ToastKind::Info, title, desc, Some(3600), None)
    }

    pub fn loading(&mut self, title: impl Into<String>, desc: Option<String>) -> u64 {
        self.push(ToastKind::Loading, title, desc, None, None)
    }

    /// Update an existing toast in place (e.g. morphing a `Loading` orb into a `Success` blob).
    pub fn update(
        &mut self,
        id: u64,
        kind: ToastKind,
        title: impl Into<String>,
        description: Option<String>,
        duration_ms: Option<u64>,
        action: Option<ToastAction>,
    ) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            let now = Instant::now();
            entry.kind = kind;
            entry.title = title.into();
            entry.description = description;
            entry.action = action;
            entry.duration = match (kind, duration_ms) {
                (ToastKind::Loading, None) => None,
                (_, Some(ms)) => Some(Duration::from_millis(ms)),
                (_, None) => Some(Duration::from_millis(3600)),
            };
            entry.elapsed_paused = Duration::ZERO;
            entry.last_tick = now;
            entry.dismissing = false;
            entry.dismiss_started = None;
            // Brief recoil so the morph feels liquid and alive.
            entry.morph_t = 0.28;
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id && !e.dismissing) {
            entry.dismissing = true;
            entry.dismiss_started = Some(Instant::now());
        }
    }

    pub fn has_active(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Render the bottom-right gooey toast stack and return any triggered `ToastActionTag`.
    pub fn render(&mut self, ctx: &egui::Context, p: &BeaconPalette) -> Vec<ToastActionTag> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        let now = Instant::now();
        let mut triggered_actions = Vec::new();
        let mut needs_repaint = false;

        // Tick timers & spring morph progress
        for entry in &mut self.entries {
            let dt = now.duration_since(entry.last_tick);
            entry.last_tick = now;
            let dt_s = dt.as_secs_f32().clamp(0.001, 0.08);

            if !entry.hovered && !entry.dismissing {
                entry.elapsed_paused += dt;
            }
            if !entry.dismissing
                && let Some(max_dur) = entry.duration
                && entry.elapsed_paused >= max_dur
            {
                entry.dismissing = true;
                entry.dismiss_started = Some(now);
            }

            let target_morph = if entry.dismissing { 0.0 } else { 1.0 };
            let speed = if entry.dismissing { 11.0 } else { 8.5 };
            entry.morph_t += (target_morph - entry.morph_t) * (speed * dt_s).min(1.0);
            if (target_morph - entry.morph_t).abs() > 0.004 || entry.kind == ToastKind::Loading {
                needs_repaint = true;
            }
            if entry.duration.is_some() && !entry.dismissing {
                needs_repaint = true;
            }
        }

        // Remove fully dismissed toasts
        self.entries.retain(|e| {
            if !e.dismissing {
                return true;
            }
            e.dismiss_started
                .map(|t| now.duration_since(t) < Duration::from_millis(260))
                .unwrap_or(false)
        });

        if self.entries.is_empty() {
            return Vec::new();
        }

        if needs_repaint {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let mut dismiss_ids = Vec::new();

        egui::Area::new(egui::Id::unique("beacon_goey_toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    for entry in &mut self.entries {
                        let t = ease_out_back(entry.morph_t.clamp(0.0, 1.0));
                        let alpha = entry.morph_t.clamp(0.0, 1.0);

                        let (accent, accent_bg) = match entry.kind {
                            ToastKind::Default => (p.text_secondary, p.surface_elevated),
                            ToastKind::Success => (p.success, p.success_soft),
                            ToastKind::Error => (p.danger, p.danger_soft),
                            ToastKind::Warning => (p.warning, p.warning_soft),
                            ToastKind::Info | ToastKind::Loading => (p.accent, p.accent_soft),
                        };

                        let has_desc = entry.description.is_some();
                        let has_act = entry.action.is_some();
                        let body_w_full = 290.0f32;
                        let body_w = (body_w_full * t.clamp(0.05, 1.0)).max(24.0);
                        let card_h = if has_desc && has_act {
                            82.0
                        } else if has_desc || has_act {
                            64.0
                        } else {
                            44.0
                        };
                        let orb_d = 38.0f32;
                        let gap = 8.0 * t.clamp(0.0, 1.0);
                        let total_w = orb_d + gap + body_w;

                        let (row_rect, resp) =
                            ui.allocate_exact_size(Vec2::new(total_w, card_h), egui::Sense::hover());
                        entry.hovered = resp.hovered();

                        let painter = ui.painter();
                        let orb_center = Pos2::new(
                            row_rect.right() - orb_d * 0.5,
                            row_rect.top() + orb_d * 0.5 + 3.0,
                        );
                        let body_rect = Rect::from_min_max(
                            Pos2::new(row_rect.left(), row_rect.top()),
                            Pos2::new(row_rect.right() - orb_d - gap, row_rect.bottom()),
                        );

                        let bg = with_alpha(p.surface_elevated, (alpha * 246.0) as u8);
                        let border = with_alpha(p.hairline, (alpha * 255.0) as u8);
                        let shadow_col = with_alpha(p.shadow, (alpha * 130.0) as u8);

                        // Subtle drop shadow under gooey silhouette
                        if alpha > 0.1 {
                            painter.rect_filled(
                                body_rect.translate(Vec2::new(0.0, 4.0)),
                                CornerRadius::same(16),
                                shadow_col,
                            );
                            painter.circle_filled(
                                orb_center + Vec2::new(0.0, 4.0),
                                orb_d * 0.5,
                                shadow_col,
                            );
                        }

                        // Organic gooey neck connecting body blob and circular status orb!
                        if t > 0.18 && gap > 0.5 {
                            let neck_y = orb_center.y;
                            let neck_h = 10.0 + 7.0 * (1.0 - (t - 0.5).abs() * 1.4).max(0.0);
                            let x0 = body_rect.right() - 6.0;
                            let x1 = orb_center.x - orb_d * 0.28;
                            let mid_x = (x0 + x1) * 0.5;
                            let pts = vec![
                                Pos2::new(x0, neck_y - neck_h),
                                Pos2::new(mid_x, neck_y - neck_h * 0.52),
                                Pos2::new(x1, neck_y - neck_h * 0.9),
                                Pos2::new(x1, neck_y + neck_h * 0.9),
                                Pos2::new(mid_x, neck_y + neck_h * 0.52),
                                Pos2::new(x0, neck_y + neck_h),
                            ];
                            painter.add(epaint::PathShape::convex_polygon(
                                pts,
                                bg,
                                Stroke::NONE,
                            ));
                        }

                        // Body card
                        painter.rect(
                            body_rect,
                            CornerRadius::same(15),
                            bg,
                            Stroke::new(1.0, border),
                            egui::StrokeKind::Inside,
                        );

                        // Progress hairline along bottom of body card
                        if let Some(dur) = entry.duration
                            && alpha > 0.25
                        {
                            let frac = (1.0 - entry.elapsed_paused.as_secs_f32() / dur.as_secs_f32())
                                .clamp(0.0, 1.0);
                            let bar_rect = Rect::from_min_max(
                                Pos2::new(body_rect.left() + 14.0, body_rect.bottom() - 3.0),
                                Pos2::new(
                                    body_rect.left() + 14.0 + (body_rect.width() - 28.0) * frac,
                                    body_rect.bottom() - 1.5,
                                ),
                            );
                            painter.rect_filled(
                                bar_rect,
                                CornerRadius::same(2),
                                with_alpha(accent, (alpha * 190.0) as u8),
                            );
                        }

                        // Status icon orb
                        painter.circle(
                            orb_center,
                            orb_d * 0.5,
                            bg,
                            Stroke::new(1.2, with_alpha(accent, (alpha * 165.0) as u8)),
                        );
                        painter.circle_filled(
                            orb_center,
                            orb_d * 0.36,
                            with_alpha(accent_bg, (alpha * 220.0) as u8),
                        );
                        draw_toast_glyph(
                            painter,
                            orb_center,
                            entry.kind,
                            with_alpha(accent, (alpha * 255.0) as u8),
                            entry.created_at,
                        );

                        // Content inside body card when sufficiently expanded
                        if entry.morph_t > 0.42 {
                            let content_alpha = ((entry.morph_t - 0.42) / 0.58).clamp(0.0, 1.0);
                            let fg = with_alpha(p.text_primary, (content_alpha * 255.0) as u8);
                            let fg2 = with_alpha(p.text_secondary, (content_alpha * 235.0) as u8);

                            let mut y = body_rect.top() + 11.0;
                            let tx = body_rect.left() + 14.0;
                            let close_rect = Rect::from_center_size(
                                Pos2::new(body_rect.right() - 14.0, body_rect.top() + 14.0),
                                Vec2::splat(16.0),
                            );
                            let close_resp = ui.interact(
                                close_rect,
                                ui.make_persistent_id(("toast_close", entry.id)),
                                egui::Sense::click(),
                            );
                            if close_resp.clicked() {
                                dismiss_ids.push(entry.id);
                            }
                            painter.text(
                                close_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "×",
                                egui::FontId::proportional(13.0),
                                if close_resp.hovered() { fg } else { fg2 },
                            );

                            painter.text(
                                Pos2::new(tx, y),
                                egui::Align2::LEFT_TOP,
                                truncate(&entry.title, 34),
                                egui::FontId::proportional(13.0),
                                fg,
                            );
                            y += 19.0;

                            if let Some(desc) = &entry.description {
                                painter.text(
                                    Pos2::new(tx, y),
                                    egui::Align2::LEFT_TOP,
                                    truncate(desc, 44),
                                    egui::FontId::proportional(11.5),
                                    fg2,
                                );
                                y += 18.0;
                            }

                            if let Some(act) = &entry.action {
                                let label_g = painter.layout_no_wrap(
                                    act.label.clone(),
                                    egui::FontId::proportional(11.5),
                                    Color32::WHITE,
                                );
                                let btn_rect = Rect::from_min_size(
                                    Pos2::new(tx, y.min(body_rect.bottom() - 25.0)),
                                    Vec2::new(label_g.size().x + 16.0, 20.0),
                                );
                                let act_resp = ui.interact(
                                    btn_rect,
                                    ui.make_persistent_id(("toast_act", entry.id)),
                                    egui::Sense::click(),
                                );
                                let btn_bg = if act_resp.hovered() {
                                    accent
                                } else {
                                    with_alpha(accent, (content_alpha * 220.0) as u8)
                                };
                                painter.rect_filled(btn_rect, CornerRadius::same(10), btn_bg);
                                painter.galley(
                                    Pos2::new(
                                        btn_rect.left() + 8.0,
                                        btn_rect.center().y - label_g.size().y * 0.5,
                                    ),
                                    label_g,
                                    with_alpha(Color32::WHITE, (content_alpha * 255.0) as u8),
                                );
                                if act_resp.clicked() {
                                    triggered_actions.push(act.tag.clone());
                                    dismiss_ids.push(entry.id);
                                }
                            }
                        }
                    }
                });
            });

        for id in dismiss_ids {
            self.dismiss(id);
        }

        triggered_actions
    }
}

fn draw_toast_glyph(painter: &egui::Painter, c: Pos2, kind: ToastKind, col: Color32, created_at: Instant) {
    let s = Stroke::new(2.0, col);
    match kind {
        ToastKind::Success => {
            painter.line_segment([c + Vec2::new(-5.0, 0.5), c + Vec2::new(-1.2, 4.2)], s);
            painter.line_segment([c + Vec2::new(-1.2, 4.2), c + Vec2::new(5.5, -4.0)], s);
        }
        ToastKind::Error => {
            painter.line_segment([c + Vec2::new(-4.0, -4.0), c + Vec2::new(4.0, 4.0)], s);
            painter.line_segment([c + Vec2::new(4.0, -4.0), c + Vec2::new(-4.0, 4.0)], s);
        }
        ToastKind::Warning => {
            painter.line_segment([c + Vec2::new(0.0, -5.0), c + Vec2::new(0.0, 1.5)], s);
            painter.circle_filled(c + Vec2::new(0.0, 5.0), 1.3, col);
        }
        ToastKind::Info | ToastKind::Default => {
            painter.circle_filled(c + Vec2::new(0.0, -4.5), 1.3, col);
            painter.line_segment([c + Vec2::new(0.0, -1.0), c + Vec2::new(0.0, 5.0)], s);
        }
        ToastKind::Loading => {
            let phase = (created_at.elapsed().as_secs_f32() * 6.0) % std::f32::consts::TAU;
            let mut pts = Vec::with_capacity(14);
            for i in 0..14 {
                let a = phase + (i as f32 / 13.0) * std::f32::consts::PI * 1.4;
                pts.push(c + Vec2::new(a.cos() * 6.2, a.sin() * 6.2));
            }
            painter.add(epaint::PathShape::line(pts, s));
        }
    }
}

fn ease_out_back(x: f32) -> f32 {
    let c1 = 1.4;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

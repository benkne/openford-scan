//! Look and feel: colours, fonts and small drawing helpers.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x12, 0x17);
pub const PANEL: Color32 = Color32::from_rgb(0x13, 0x19, 0x20);
pub const CARD: Color32 = Color32::from_rgb(0x1A, 0x21, 0x2B);
pub const CARD_HI: Color32 = Color32::from_rgb(0x22, 0x2B, 0x37);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x34, 0x41);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);
pub const MUTED: Color32 = Color32::from_rgb(0x8B, 0x98, 0xA8);
pub const ACCENT: Color32 = Color32::from_rgb(0x4F, 0x8C, 0xFF);
pub const GOOD: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
pub const WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const BAD: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
pub const PURPLE: Color32 = Color32::from_rgb(0xA7, 0x8B, 0xFA);
pub const TEAL: Color32 = Color32::from_rgb(0x2D, 0xD4, 0xBF);

pub const SERIES: [Color32; 6] = [ACCENT, GOOD, WARN, PURPLE, TEAL, BAD];

pub fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x0B, 0x0F, 0x14);
    v.faint_bg_color = CARD;
    v.window_rounding = Rounding::same(12.0);
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0_f32, TEXT);
    v.hyperlink_color = ACCENT;
    v.override_text_color = Some(TEXT);
    let r = Rounding::same(8.0);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x2A, 0x35, 0x44);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2A, 0x35, 0x44);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.7));
    v.widgets.hovered.rounding = r;
    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.6);
    v.widgets.active.weak_bg_fill = ACCENT.gamma_multiply(0.6);
    v.widgets.active.rounding = r;
    v.widgets.open.rounding = r;
    ctx.set_visuals(v);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    use egui::{FontFamily, TextStyle};
    style.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, add)
        .inner
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(24.0).strong().color(TEXT));
    if !subtitle.is_empty() {
        ui.label(egui::RichText::new(subtitle).size(13.5).color(MUTED));
    }
    ui.add_space(8.0);
}

pub fn card_title(ui: &mut Ui, title: &str) {
    ui.label(egui::RichText::new(title).size(15.5).strong().color(TEXT));
    ui.add_space(2.0);
}

/// A small rounded badge.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(11.5), color);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(size.y / 2.0), color.gamma_multiply(0.16));
    p.rect_stroke(rect, Rounding::same(size.y / 2.0), Stroke::new(1.0_f32, color.gamma_multiply(0.35)));
    p.galley(rect.min + Vec2::new(7.0, 3.0), galley, color);
    resp
}

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let b = egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong())
        .fill(if enabled { ACCENT } else { ACCENT.gamma_multiply(0.35) })
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

pub fn danger_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let b = egui::Button::new(egui::RichText::new(text).color(BAD))
        .fill(BAD.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, BAD.gamma_multiply(0.5)))
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(0.0, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

pub fn ghost_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let b = egui::Button::new(text).rounding(Rounding::same(8.0)).min_size(Vec2::new(0.0, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

/// A clickable tile with an icon, a title and a short description.
pub fn action_tile(ui: &mut Ui, size: Vec2, icon: &str, title: &str, desc: &str, color: Color32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(12.0), if hovered { CARD_HI } else { CARD });
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, if hovered { color.gamma_multiply(0.7) } else { BORDER }));
    let alpha = if enabled { 1.0 } else { 0.4 };
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(16.0, 16.0), Vec2::splat(38.0));
    p.rect_filled(icon_rect, Rounding::same(10.0), color.gamma_multiply(0.16 * alpha));
    p.text(icon_rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), color.gamma_multiply(alpha));
    p.text(rect.min + Vec2::new(16.0, 66.0), Align2::LEFT_TOP, title, FontId::proportional(15.0), TEXT.gamma_multiply(alpha));
    let galley = p.layout(desc.to_string(), FontId::proportional(12.5), MUTED.gamma_multiply(alpha), size.x - 32.0);
    p.galley(rect.min + Vec2::new(16.0, 88.0), galley, MUTED);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// A stat tile: small caption, a big value and a coloured footnote.
pub fn stat_tile(ui: &mut Ui, size: Vec2, caption: &str, value: &str, foot: &str, foot_color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(12.0), CARD);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, BORDER));
    p.text(rect.min + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, caption.to_uppercase(), FontId::proportional(11.0), MUTED);
    let val = p.layout(value.to_string(), FontId::proportional(19.0), TEXT, size.x - 32.0);
    p.galley(rect.min + Vec2::new(16.0, 34.0), val, TEXT);
    p.text(Pos2::new(rect.min.x + 16.0, rect.max.y - 14.0), Align2::LEFT_BOTTOM, foot, FontId::proportional(12.0), foot_color);
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = ((a1 - a0).abs() / 3.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

/// A round dial for one live value.
pub fn dial(ui: &mut Ui, size: f32, title: &str, value: Option<f64>, unit: &str, min: f64, max: f64, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size * 0.92), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(12.0), CARD);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, BORDER));
    let c = Pos2::new(rect.center().x, rect.min.y + size * 0.50);
    let r = size * 0.34;
    p.add(Shape::line(arc_points(c, r, 135.0, 405.0), Stroke::new(10.0_f32, BORDER)));
    if let Some(v) = value {
        let f = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        if f > 0.002 {
            p.add(Shape::line(arc_points(c, r, 135.0, 135.0 + 270.0 * f), Stroke::new(10.0_f32, color)));
        }
        // tick at the end
        let a = (135.0 + 270.0 * f).to_radians();
        p.circle_filled(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()), 6.5, TEXT);
    }
    let txt = value.map(fmt_value).unwrap_or_else(|| "—".into());
    p.text(c - Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, txt, FontId::proportional(size * 0.15), TEXT);
    p.text(c + Vec2::new(0.0, size * 0.10), Align2::CENTER_CENTER, unit, FontId::proportional(12.5), MUTED);
    p.text(Pos2::new(rect.center().x, rect.max.y - 14.0), Align2::CENTER_BOTTOM, title, FontId::proportional(13.0), MUTED);
}

pub fn fmt_value(v: f64) -> String {
    let a = v.abs();
    if (v - v.round()).abs() < 1e-6 || a >= 100.0 {
        format!("{:.0}", v)
    } else if a >= 10.0 {
        format!("{:.1}", v)
    } else {
        format!("{:.2}", v)
    }
}

/// One chart line: label, colour, (time, value) points, axis min, axis max.
pub type Series = (String, Color32, Vec<(f64, f64)>, f64, f64);

/// A line chart of recent samples (x = seconds, y = value).
pub fn line_chart(ui: &mut Ui, size: Vec2, series: &[Series], span: f64, now: f64) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(12.0), CARD);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, BORDER));
    let plot = Rect::from_min_max(rect.min + Vec2::new(14.0, 34.0), rect.max - Vec2::new(14.0, 26.0));
    for i in 0..=4 {
        let y = plot.min.y + plot.height() * i as f32 / 4.0;
        p.line_segment([Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)], Stroke::new(1.0_f32, BORDER.gamma_multiply(0.6)));
    }
    for s in 0..=6 {
        let x = plot.min.x + plot.width() * s as f32 / 6.0;
        let secs = span * (1.0 - s as f64 / 6.0);
        p.text(Pos2::new(x, plot.max.y + 6.0), Align2::CENTER_TOP, format!("-{secs:.0}s"), FontId::proportional(10.5), MUTED);
    }
    let mut legend_x = rect.min.x + 14.0;
    for (name, color, pts, min, max) in series {
        p.circle_filled(Pos2::new(legend_x + 4.0, rect.min.y + 19.0), 4.0, *color);
        let r = p.text(Pos2::new(legend_x + 12.0, rect.min.y + 12.0), Align2::LEFT_TOP, name, FontId::proportional(12.0), *color);
        legend_x = r.max.x + 14.0;
        let line: Vec<Pos2> = pts
            .iter()
            .filter(|(t, _)| now - *t <= span)
            .map(|(t, v)| {
                let fx = 1.0 - ((now - t) / span) as f32;
                let fy = ((v - min) / (max - min).max(1e-9)).clamp(0.0, 1.0) as f32;
                Pos2::new(plot.min.x + fx * plot.width(), plot.max.y - fy * plot.height())
            })
            .collect();
        if line.len() >= 2 {
            p.add(Shape::line(line, Stroke::new(2.0_f32, *color)));
        }
    }
    if series.iter().all(|s| s.2.is_empty()) {
        p.text(plot.center(), Align2::CENTER_CENTER, "Start live data to see the chart", FontId::proportional(13.0), MUTED);
    }
}

/// The app's own mark: a simple gradient-like rounded square with a pulse line.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(size * 0.28), ACCENT);
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.min.x, rect.center().y), rect.max),
        Rounding { nw: 0.0, ne: 0.0, sw: size * 0.28, se: size * 0.28 },
        Color32::from_rgb(0x3A, 0x6F, 0xE0),
    );
    let s = size;
    let o = rect.min;
    let pts =
        [(0.18, 0.55), (0.36, 0.55), (0.45, 0.30), (0.56, 0.75), (0.65, 0.50), (0.82, 0.50)].iter().map(|(x, y)| Pos2::new(o.x + x * s, o.y + y * s)).collect();
    p.add(Shape::line(pts, Stroke::new(size * 0.08, Color32::WHITE)));
}

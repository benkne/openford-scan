//! Look and feel: colours, fonts and small drawing helpers.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};

/// The colours of one theme.
pub struct Palette {
    /// Header, sidebar and status bar.
    pub bg: Color32,
    /// Page background.
    pub panel: Color32,
    pub card: Color32,
    /// Raised card and resting button.
    pub card_hi: Color32,
    pub hover: Color32,
    /// Text fields, terminal and log.
    pub well: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub purple: Color32,
    pub teal: Color32,
}

impl Palette {
    /// Chart and dial colours, in order.
    pub fn series(&self) -> [Color32; 6] {
        [self.accent, self.good, self.warn, self.purple, self.teal, self.bad]
    }
}

static DARK: Palette = Palette {
    bg: Color32::from_rgb(0x0E, 0x12, 0x17),
    panel: Color32::from_rgb(0x13, 0x19, 0x20),
    card: Color32::from_rgb(0x1A, 0x21, 0x2B),
    card_hi: Color32::from_rgb(0x22, 0x2B, 0x37),
    hover: Color32::from_rgb(0x2A, 0x35, 0x44),
    well: Color32::from_rgb(0x0B, 0x0F, 0x14),
    border: Color32::from_rgb(0x2A, 0x34, 0x41),
    text: Color32::from_rgb(0xE6, 0xED, 0xF3),
    muted: Color32::from_rgb(0x8B, 0x98, 0xA8),
    accent: Color32::from_rgb(0x4F, 0x8C, 0xFF),
    good: Color32::from_rgb(0x34, 0xD3, 0x99),
    warn: Color32::from_rgb(0xFB, 0xBF, 0x24),
    bad: Color32::from_rgb(0xF8, 0x71, 0x71),
    purple: Color32::from_rgb(0xA7, 0x8B, 0xFA),
    teal: Color32::from_rgb(0x2D, 0xD4, 0xBF),
};

static LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    panel: Color32::from_rgb(0xED, 0xF1, 0xF7),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_hi: Color32::from_rgb(0xE4, 0xEA, 0xF3),
    hover: Color32::from_rgb(0xD8, 0xE1, 0xEE),
    well: Color32::from_rgb(0xF6, 0xF8, 0xFB),
    border: Color32::from_rgb(0xCD, 0xD6, 0xE3),
    text: Color32::from_rgb(0x14, 0x20, 0x3D),
    muted: Color32::from_rgb(0x55, 0x62, 0x7A),
    accent: Color32::from_rgb(0x25, 0x63, 0xEB),
    good: Color32::from_rgb(0x0A, 0x7A, 0x50),
    warn: Color32::from_rgb(0x93, 0x5C, 0x00),
    bad: Color32::from_rgb(0xC9, 0x2A, 0x2A),
    purple: Color32::from_rgb(0x6A, 0x45, 0xD4),
    teal: Color32::from_rgb(0x0B, 0x74, 0x80),
};

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

/// The palette of the current theme.
pub fn pal() -> &'static Palette {
    if is_light() {
        &LIGHT
    } else {
        &DARK
    }
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

/// Family for names, buttons and small titles: Barlow SemiBold.
const STRONG: &str = "strong";
/// Family for page titles, readouts and the app name: Barlow Semi Condensed SemiBold.
const DISPLAY: &str = "display";

pub fn strong(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(STRONG.into()))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(DISPLAY.into()))
}

/// Barlow for the interface and B612 Mono for VINs, codes and raw traffic.
/// egui's own fonts stay behind them as a fallback for symbols and emoji.
fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontFamily};
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mut add = |family: FontFamily, name: &str, data: FontData, fallback: &[String]| {
        fonts.font_data.insert(name.to_owned(), data);
        let mut list = vec![name.to_owned()];
        list.extend_from_slice(fallback);
        fonts.families.insert(family, list);
    };
    add(FontFamily::Proportional, "Barlow-Medium", FontData::from_static(include_bytes!("../assets/fonts/Barlow-Medium.ttf")), &fallback);
    add(FontFamily::Name(STRONG.into()), "Barlow-SemiBold", FontData::from_static(include_bytes!("../assets/fonts/Barlow-SemiBold.ttf")), &fallback);
    add(
        FontFamily::Name(DISPLAY.into()),
        "BarlowSemiCondensed-SemiBold",
        FontData::from_static(include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf")),
        &fallback,
    );
    add(FontFamily::Monospace, "B612Mono", FontData::from_static(include_bytes!("../assets/fonts/B612Mono-Regular.ttf")), &fallback);
    ctx.set_fonts(fonts);
}

/// Switches between the light and dark look.
pub fn set_theme(ctx: &egui::Context, light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = pal().panel;
    v.window_fill = pal().card;
    v.extreme_bg_color = pal().well;
    v.faint_bg_color = pal().card;
    v.window_rounding = Rounding::same(12.0);
    v.window_stroke = Stroke::new(1.0_f32, pal().border);
    v.selection.bg_fill = pal().accent.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0_f32, pal().text);
    v.hyperlink_color = pal().accent;
    v.override_text_color = Some(pal().text);
    let r = Rounding::same(8.0);
    v.widgets.noninteractive.bg_fill = pal().card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal().border);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.bg_fill = pal().card_hi;
    v.widgets.inactive.weak_bg_fill = pal().card_hi;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal().border);
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.bg_fill = pal().hover;
    v.widgets.hovered.weak_bg_fill = pal().hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal().accent.gamma_multiply(0.7));
    v.widgets.hovered.rounding = r;
    v.widgets.active.bg_fill = pal().accent.gamma_multiply(0.6);
    v.widgets.active.weak_bg_fill = pal().accent.gamma_multiply(0.6);
    v.widgets.active.rounding = r;
    v.widgets.open.rounding = r;
    ctx.set_visuals(v);
}

/// Sets up fonts, spacing and colours; call once at start.
pub fn apply_theme(ctx: &egui::Context, light: bool) {
    install_fonts(ctx);
    set_theme(ctx, light);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    use egui::{FontFamily, TextStyle};
    style.text_styles = [
        (TextStyle::Heading, display(27.0)),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Button, strong(15.0)),
        (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(pal().card)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, pal().border))
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, add)
        .inner
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).font(display(27.0)).color(pal().text));
    if !subtitle.is_empty() {
        ui.label(egui::RichText::new(subtitle).size(14.5).color(pal().muted));
    }
    ui.add_space(8.0);
}

pub fn card_title(ui: &mut Ui, title: &str) {
    ui.label(egui::RichText::new(title).font(strong(16.5)).color(pal().text));
    ui.add_space(2.0);
}

/// A small rounded badge.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(12.5), color);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(size.y / 2.0), color.gamma_multiply(0.16));
    p.rect_stroke(rect, Rounding::same(size.y / 2.0), Stroke::new(1.0_f32, color.gamma_multiply(0.35)));
    p.galley(rect.min + Vec2::new(7.0, 3.0), galley, color);
    resp
}

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    // On a light page a washed-out accent with white text would disappear, so go grey instead.
    let (fill, ink) = match (enabled, is_light()) {
        (true, _) => (pal().accent, Color32::WHITE),
        (false, false) => (pal().accent.gamma_multiply(0.35), Color32::WHITE),
        (false, true) => (pal().border, pal().text),
    };
    let b = egui::Button::new(egui::RichText::new(text).color(ink)).fill(fill).rounding(Rounding::same(8.0)).min_size(Vec2::new(0.0, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

pub fn danger_button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    let b = egui::Button::new(egui::RichText::new(text).color(pal().bad))
        .fill(pal().bad.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, pal().bad.gamma_multiply(0.5)))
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
    p.rect_filled(rect, Rounding::same(12.0), if hovered { pal().card_hi } else { pal().card });
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, if hovered { color.gamma_multiply(0.7) } else { pal().border }));
    let alpha = match (enabled, is_light()) {
        (true, _) => 1.0,
        (false, true) => 0.6,
        (false, false) => 0.4,
    };
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(16.0, 16.0), Vec2::splat(38.0));
    p.rect_filled(icon_rect, Rounding::same(10.0), color.gamma_multiply(0.16 * alpha));
    p.text(icon_rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), color.gamma_multiply(alpha));
    p.text(rect.min + Vec2::new(16.0, 66.0), Align2::LEFT_TOP, title, strong(16.0), pal().text.gamma_multiply(alpha));
    let galley = p.layout(desc.to_string(), FontId::proportional(12.5), pal().muted.gamma_multiply(alpha), size.x - 32.0);
    p.galley(rect.min + Vec2::new(16.0, 88.0), galley, pal().muted);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// A stat tile: small caption, a big value and a coloured footnote.
pub fn stat_tile(ui: &mut Ui, size: Vec2, caption: &str, value: &str, foot: &str, foot_color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(12.0), pal().card);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, pal().border));
    p.text(rect.min + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, caption, FontId::proportional(13.0), pal().muted);
    // Long values shrink to stay on one line, sharing the baseline area of the short ones.
    let room = size.x - 32.0;
    let mut val = p.layout_no_wrap(value.to_string(), display(21.0), pal().text);
    if val.size().x > room {
        val = p.layout(value.to_string(), display((21.0 * room / val.size().x - 0.5).max(11.0)), pal().text, room);
    }
    p.galley(Pos2::new(rect.min.x + 16.0, rect.min.y + 47.0 - val.size().y / 2.0), val, pal().text);
    p.text(Pos2::new(rect.min.x + 16.0, rect.max.y - 14.0), Align2::LEFT_BOTTOM, foot, FontId::proportional(13.0), foot_color);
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
    p.rect_filled(rect, Rounding::same(12.0), pal().card);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, pal().border));
    let c = Pos2::new(rect.center().x, rect.min.y + size * 0.50);
    let r = size * 0.34;
    p.add(Shape::line(arc_points(c, r, 135.0, 405.0), Stroke::new(10.0_f32, pal().border)));
    if let Some(v) = value {
        let f = ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        if f > 0.002 {
            p.add(Shape::line(arc_points(c, r, 135.0, 135.0 + 270.0 * f), Stroke::new(10.0_f32, color)));
        }
        // tick at the end
        let a = (135.0 + 270.0 * f).to_radians();
        p.circle_filled(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()), 6.5, pal().text);
    }
    let txt = value.map(fmt_value).unwrap_or_else(|| "—".into());
    p.text(c - Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, txt, display(size * 0.18), pal().text);
    p.text(c + Vec2::new(0.0, size * 0.10), Align2::CENTER_CENTER, unit, FontId::proportional(13.5), pal().muted);
    p.text(Pos2::new(rect.center().x, rect.max.y - 14.0), Align2::CENTER_BOTTOM, title, FontId::proportional(14.0), pal().muted);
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
    p.rect_filled(rect, Rounding::same(12.0), pal().card);
    p.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, pal().border));
    let plot = Rect::from_min_max(rect.min + Vec2::new(14.0, 34.0), rect.max - Vec2::new(14.0, 26.0));
    for i in 0..=4 {
        let y = plot.min.y + plot.height() * i as f32 / 4.0;
        p.line_segment([Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)], Stroke::new(1.0_f32, pal().border.gamma_multiply(0.6)));
    }
    for s in 0..=6 {
        let x = plot.min.x + plot.width() * s as f32 / 6.0;
        let secs = span * (1.0 - s as f64 / 6.0);
        p.text(Pos2::new(x, plot.max.y + 6.0), Align2::CENTER_TOP, format!("-{secs:.0}s"), FontId::proportional(11.5), pal().muted);
    }
    let mut legend_x = rect.min.x + 14.0;
    for (name, color, pts, min, max) in series {
        p.circle_filled(Pos2::new(legend_x + 4.0, rect.min.y + 19.0), 4.0, *color);
        let r = p.text(Pos2::new(legend_x + 12.0, rect.min.y + 12.0), Align2::LEFT_TOP, name, FontId::proportional(13.0), *color);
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
        p.text(plot.center(), Align2::CENTER_CENTER, "Start live data to see the chart", FontId::proportional(14.0), pal().muted);
    }
}

/// The light / dark switch in the header.
pub fn theme_switch(ui: &mut Ui) {
    let light = is_light();
    let (icon, hint) = if light { ("🌙", "Switch to dark mode") } else { ("☀", "Switch to light mode") };
    let b = egui::Button::new(egui::RichText::new(icon).size(17.0)).rounding(Rounding::same(8.0)).min_size(Vec2::splat(34.0));
    if ui.add(b).on_hover_text(hint).clicked() {
        set_theme(ui.ctx(), !light);
    }
}

/// The app's own mark: the car's OBD-II socket with the two CAN pins lit.
///
/// The picture is resampled to the exact pixel size on screen, so it stays sharp at any scaling.
pub fn logo(ui: &mut Ui, size: f32) {
    let ppp = ui.ctx().pixels_per_point();
    let px = (size * ppp).round().max(1.0) as u32;
    let id = egui::Id::new(("logo", px));
    let cached = ui.data(|d| d.get_temp::<egui::TextureHandle>(id));
    let tex = cached.unwrap_or_else(|| {
        // Below about 56 pixels the 16 separate pins blur, so use the simplified drawing.
        let png: &[u8] = if px < 56 { include_bytes!("../assets/icon-small.png") } else { include_bytes!("../assets/icon.png") };
        let img = image::load_from_memory(png).expect("bundled icon is a valid PNG").to_rgba8();
        let img = image::imageops::resize(&img, px, px, image::imageops::FilterType::Lanczos3);
        let img = egui::ColorImage::from_rgba_unmultiplied([px as usize; 2], img.as_raw());
        let tex = ui.ctx().load_texture("logo", img, egui::TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let min = Pos2::new((rect.min.x * ppp).round() / ppp, (rect.min.y * ppp).round() / ppp);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().image(tex.id(), Rect::from_min_size(min, Vec2::splat(px as f32 / ppp)), uv, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_switch_toggles_on_click() {
        let ctx = egui::Context::default();
        apply_theme(&ctx, false);
        let pos = Pos2::new(20.0, 20.0);
        let click = |ctx: &egui::Context| {
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for events in [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]] {
                let input = egui::RawInput { events, ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, theme_switch);
                });
            }
        };
        click(&ctx);
        assert!(is_light());
        assert!(!ctx.style().visuals.dark_mode);
        click(&ctx);
        assert!(!is_light());
        assert!(ctx.style().visuals.dark_mode);
    }
}

//! Główne okno SnapCiach — w tym samym stylu co Fernnote:
//! menu po lewej z „pigułką”, duży nagłówek, karty z kropką-gradientem, poświata w tle,
//! gradientowe przyciski z błyskiem, przełączniki i „chipy”.
//! Okno to osobny proces; wycinaniem zajmuje się program w tle (agent) — rozmawiają przez ipc.rs.

use crate::i18n::{t, tf};
use crate::config::{self, AppTarget, Config};
use crate::modebar::{mode_icon, SnipMode};
use crate::sounds::{self, Sound};
use crate::theme::{self, Rgb};
use crate::{icons, ipc, update, winutil};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontFamily, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "SnapCiach";

// ── Paleta Fernnote ──────────────────────────────────────────────────────────

// Kolory z aktualnego motywu (te same wzory co w Fernnote).
fn bg_c() -> Color32 {
    c(theme::window_bg())
}
fn surface() -> Color32 {
    let t = theme::current().tint;
    Color32::from_rgba_unmultiplied(t.0, t.1, t.2, 158)
}
fn surface_solid_c() -> Color32 {
    c(theme::surface_solid())
}
fn line() -> Color32 {
    let l = theme::current().line;
    Color32::from_rgba_unmultiplied(l.0, l.1, l.2, 23)
}
fn line2() -> Color32 {
    let l = theme::current().line;
    Color32::from_rgba_unmultiplied(l.0, l.1, l.2, 41)
}
fn text_c() -> Color32 {
    c(theme::text_col())
}
fn muted_c() -> Color32 {
    c(theme::muted())
}
fn faint_c() -> Color32 {
    c(theme::faint())
}
/// Jasny, „gorący” odcień akcentu (napisy, ikony aktywne).
fn hot_c() -> Color32 {
    c(theme::mix(theme::current().acc, (255, 255, 255), 0.35))
}
const GREEN: Color32 = Color32::from_rgb(0x2F, 0xBF, 0x71);
const UV: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

fn alpha(col: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = col.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn ease(t: f32) -> f32 {
    theme::ease_out_cubic(t)
}

/// „Sprężynka” jak w Fernnote (cubic-bezier(.34,1.56,.64,1)) — lekko przestrzeliwuje.
fn spring(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 + 2.7 * (t - 1.0).powi(3) + 1.7 * (t - 1.0).powi(2)
}

fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("light".into()))
}

// ── Grafiki pomocnicze (gradient, poświata, błysk) ───────────────────────────

#[derive(Clone)]
struct Gfx {
    /// Podglądy motywów (gradient 120° jak w Fernnote), w kolejności theme::THEMES.
    swatches: Vec<TextureHandle>,
    grad: TextureHandle,
    orb: TextureHandle,
    shine: TextureHandle,
}

fn make_grad(ctx: &egui::Context) -> TextureHandle {
    let [a, b, cc] = theme::gradient();
    let w = 256;
    let mut px = Vec::with_capacity(w * 4);
    for i in 0..w {
        let t = i as f32 / (w - 1) as f32;
        let (p, q, f) = if t < 0.52 { (a, b, t / 0.52) } else { (b, cc, (t - 0.52) / 0.48) };
        let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
        px.extend_from_slice(&[l(p.0, q.0), l(p.1, q.1), l(p.2, q.2), 255]);
    }
    ctx.load_texture("gradient", ColorImage::from_rgba_unmultiplied([w, 1], &px), egui::TextureOptions::LINEAR)
}

fn make_gfx(ctx: &egui::Context) -> Gfx {
    let n = 128usize;
    let mut orb = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let d = (dx * dx + dy * dy).sqrt();
            let a = (1.0 - (d / 0.98).min(1.0)).powf(2.2);
            orb.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let mut shine = Vec::with_capacity(64 * 4);
    for i in 0..64 {
        let t = i as f32 / 63.0;
        let a = (1.0 - ((t - 0.5).abs() / 0.5)).max(0.0).powf(1.5) * 0.35;
        shine.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
    }
    let swatches = theme::THEMES
        .iter()
        .map(|t| {
            let (w, hh) = (96usize, 48usize);
            let mut px = Vec::with_capacity(w * hh * 4);
            // 120°: kierunek od lewego górnego do prawego dolnego rogu
            let (dx, dy) = (0.866f32, 0.5f32);
            for y in 0..hh {
                for x in 0..w {
                    let u = x as f32 / (w - 1) as f32;
                    let v = y as f32 / (hh - 1) as f32 * 0.5;
                    let f = ((u * dx + v * dy) / (dx + 0.5 * dy)).clamp(0.0, 1.0);
                    let (a, b, k) = if f < 0.52 { (t.acc2, t.mid, f / 0.52) } else { (t.mid, t.acc, (f - 0.52) / 0.48) };
                    let m = theme::mix(a, b, k);
                    px.extend_from_slice(&[m.0, m.1, m.2, 255]);
                }
            }
            ctx.load_texture(format!("sw-{}", t.key), ColorImage::from_rgba_unmultiplied([w, hh], &px), egui::TextureOptions::LINEAR)
        })
        .collect();
    Gfx {
        swatches,
        grad: make_grad(ctx),
        orb: ctx.load_texture("orb", ColorImage::from_rgba_unmultiplied([n, n], &orb), egui::TextureOptions::LINEAR),
        shine: ctx.load_texture("shine", ColorImage::from_rgba_unmultiplied([64, 1], &shine), egui::TextureOptions::LINEAR),
    }
}

fn grad_fill(p: &egui::Painter, g: &Gfx, r: Rect, radius: f32, tint: Color32) {
    p.add(egui::epaint::RectShape::filled(r, radius, tint).with_texture(g.grad.id(), UV));
}

/// Miękka poświata (jak box-shadow w Fernnote).
fn glow(p: &egui::Painter, r: Rect, radius: f32, col: Color32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    for i in 1..=6 {
        let e = i as f32 * 2.4;
        p.rect_filled(r.expand(e).translate(egui::vec2(0.0, e * 0.4)), radius + e, alpha(col, strength * 0.09 / i as f32));
    }
}

// ── Dźwięk przy najechaniu ───────────────────────────────────────────────────

fn hover_sound(ui: &egui::Ui, resp: &egui::Response) {
    let id = resp.id.with("hs");
    let now_in = resp.hovered();
    let was = ui.ctx().data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if now_in != was {
        ui.ctx().data_mut(|d| d.insert_temp(id, now_in));
        if now_in {
            let key = Id::unique("hs-last");
            let last = ui.ctx().data_mut(|d| d.get_temp::<f64>(key).unwrap_or(0.0));
            let t = ui.ctx().input(|i| i.time);
            if t - last > 0.06 {
                ui.ctx().data_mut(|d| d.insert_temp(key, t));
                sounds::play(Sound::Hover);
            }
        }
    }
}

// ── Widżety w stylu Fernnote ─────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Normal,
    Ghost,
    Danger,
}

fn button(ui: &mut egui::Ui, g: &Gfx, text: &str, icon: Option<&TextureHandle>, size: Vec2, kind: Kind) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    hover_sound(ui, &resp);
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.2);
    let down = ctx.animate_bool_with_time(resp.id.with("d"), resp.is_pointer_button_down_on(), 0.08);
    let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.05 * down));
    let radius = if size.y <= 30.0 { 10.0 } else { 12.0 };
    let p = ui.painter();
    let crimson = c(theme::accent_light());
    let tcol = match kind {
        Kind::Primary => {
            glow(p, r, radius, crimson, 0.9 + 0.8 * h);
            grad_fill(p, g, r, radius, Color32::WHITE);
            // Błysk przelatujący po najechaniu.
            let sweep = ctx.animate_bool_with_time(resp.id.with("sw"), resp.hovered(), 0.8);
            if sweep > 0.0 && sweep < 1.0 {
                let w = r.width() * 0.5;
                let x = egui::lerp((r.left() - w)..=(r.right()), ease(sweep));
                let sr = Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w, r.height()));
                p.with_clip_rect(r.shrink(1.0)).add(egui::epaint::RectShape::filled(sr, 0.0, Color32::WHITE).with_texture(g.shine.id(), UV));
                ctx.request_repaint();
            }
            Color32::WHITE
        }
        Kind::Normal => {
            p.rect_filled(r, radius, Color32::from_white_alpha((10.0 + 10.0 * h) as u8));
            p.rect_stroke(r, radius, Stroke::new(1.0, mix(line2(), Color32::from_rgba_unmultiplied(255, 160, 210, 72), h)), egui::StrokeKind::Inside);
            text_c()
        }
        Kind::Ghost => {
            p.rect_filled(r, radius, Color32::from_white_alpha((15.0 * h) as u8));
            mix(muted_c(), text_c(), h)
        }
        Kind::Danger => {
            p.rect_filled(r, radius, mix(Color32::from_white_alpha(10), Color32::from_rgba_unmultiplied(225, 29, 72, 46), h));
            p.rect_stroke(r, radius, Stroke::new(1.0, mix(line2(), Color32::from_rgba_unmultiplied(225, 29, 72, 128), h)), egui::StrokeKind::Inside);
            mix(text_c(), Color32::from_rgb(0xFF, 0x9D, 0xB7), h)
        }
    };
    let font = bold(if size.y >= 42.0 { 15.5 } else if size.y <= 30.0 { 12.5 } else { 13.5 });
    let galley = p.layout_no_wrap(text.to_string(), font, tcol);
    let is = (size.y * 0.42).min(18.0);
    let icon_w = if icon.is_some() { is + 8.0 } else { 0.0 };
    let mut x = r.center().x - (icon_w + galley.size().x) / 2.0;
    if let Some(t) = icon {
        p.image(t.id(), Rect::from_min_size(egui::pos2(x, r.center().y - is / 2.0), Vec2::splat(is)), UV, tcol);
        x += icon_w;
    }
    p.galley(egui::pos2(x, r.center().y - galley.size().y / 2.0), galley, tcol);
    if resp.clicked() {
        sounds::play(Sound::Click);
    }
    resp
}

/// Przełącznik jak w Fernnote (gradient po włączeniu, kulka na sprężynce).
fn switch(ui: &mut egui::Ui, g: &Gfx, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(44.0, 26.0), Sense::click());
    hover_sound(ui, &resp);
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
        sounds::play(Sound::Click);
    }
    let ctx = ui.ctx();
    let t = ctx.animate_bool_with_time(resp.id, *on, 0.4);
    let p = ui.painter();
    p.rect_filled(rect, 13.0, Color32::from_white_alpha(26));
    p.rect_stroke(rect, 13.0, Stroke::new(1.0, line2()), egui::StrokeKind::Inside);
    if t > 0.0 {
        grad_fill(p, g, rect, 13.0, Color32::from_white_alpha((t * 255.0) as u8));
    }
    let x = rect.left() + 12.0 + 18.0 * spring(t).clamp(-0.1, 1.1);
    p.circle_filled(egui::pos2(x, rect.center().y + 1.0), 9.5, alpha(Color32::BLACK, 0.35));
    p.circle_filled(egui::pos2(x, rect.center().y), 9.0, mix(Color32::from_rgb(0xD9, 0xC6, 0xE0), Color32::WHITE, t));
    changed
}

/// „Chip” (np. tryby wycinania).
fn chip(ui: &mut egui::Ui, g: &Gfx, text: &str, icon: Option<&TextureHandle>, on: bool) -> egui::Response {
    let font = bold(13.0);
    let gw = ui.painter().layout_no_wrap(text.to_string(), font.clone(), text_c()).size().x;
    let iw = if icon.is_some() { 24.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(gw + iw + 30.0, 36.0), Sense::click());
    hover_sound(ui, &resp);
    let ctx = ui.ctx();
    let t = ctx.animate_bool_with_time(resp.id, on, 0.3);
    let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.2);
    let p = ui.painter();
    if t > 0.0 {
        glow(p, rect, 18.0, c(theme::accent_light()), 0.6 * t);
    }
    p.rect_filled(rect, 18.0, Color32::from_white_alpha((8.0 + 8.0 * h) as u8));
    grad_fill(p, g, rect, 18.0, Color32::from_white_alpha((t * 60.0) as u8));
    p.rect_stroke(rect, 18.0, Stroke::new(1.0, mix(line2(), Color32::from_rgba_unmultiplied(255, 110, 170, 102), t)), egui::StrokeKind::Inside);
    let tcol = mix(mix(muted_c(), text_c(), h), Color32::WHITE, t);
    let mut x = rect.left() + 15.0;
    if let Some(ic) = icon {
        p.image(ic.id(), Rect::from_min_size(egui::pos2(x, rect.center().y - 9.0), Vec2::splat(18.0)), UV, tcol);
        x += iw;
    }
    p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, font, tcol);
    if resp.clicked() {
        sounds::play(Sound::Click);
    }
    resp
}

/// Karta z nagłówkiem „• TYTUŁ” (kropka z gradientem). Zwraca prostokąt karty.
fn card<R>(ui: &mut egui::Ui, g: &Gfx, title: &str, appear: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    ui.set_opacity(appear.clamp(0.0, 1.0));
    egui::Frame::new()
        .fill(surface())
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(18)
        .inner_margin(egui::Margin { left: 20, right: 20, top: 16, bottom: 18 })
        .shadow(egui::epaint::Shadow { offset: [0, 18], blur: 40, spread: 0, color: Color32::from_black_alpha(90) })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), Sense::hover());
                let p = ui.painter();
                p.circle_filled(r.center(), 7.0, alpha(c(theme::accent_light()), 0.25));
                grad_fill(p, g, Rect::from_center_size(r.center(), Vec2::splat(7.0)), 3.5, Color32::WHITE);
                ui.label(RichText::new(title.to_uppercase()).font(display(12.5)).color(muted_c()).extra_letter_spacing(1.0));
            });
            ui.add_space(6.0);
            add(ui)
        })
}

/// Kafelki motywów jak w Fernnote: podgląd z gradientem, kropka koloru tła, nazwa.
/// Zwraca klucz wybranego motywu, jeśli kliknięto inny.
fn theme_tiles(ui: &mut egui::Ui, g: &Gfx, current: &str) -> Option<&'static str> {
    let cur = match current {
        "bordo" => "ferrnote",
        "fiolet" => "neon",
        "czerwien" => "wisnia",
        "niebieski" => "ocean",
        "zielen" => "las",
        k => k,
    };
    let mut picked = None;
    let gap = 10.0;
    let avail = ui.available_width();
    let cols = ((avail + gap) / (118.0 + gap)).floor().max(1.0) as usize;
    let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
    let tile = egui::vec2(w, 84.0);
    let rows = theme::THEMES.len().div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(egui::vec2(avail, rows as f32 * (tile.y + gap)), Sense::hover());
    for (i, t) in theme::THEMES.iter().enumerate() {
        let r0 = Rect::from_min_size(area.min + egui::vec2((i % cols) as f32 * (w + gap), (i / cols) as f32 * (tile.y + gap)), tile);
        let resp = ui.interact(r0, Id::unique(("motyw", i)), Sense::click());
        hover_sound(ui, &resp);
        let on = t.key == cur;
        let ctx = ui.ctx();
        let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.3);
        let o = ctx.animate_bool_with_time(resp.id.with("on"), on, 0.3);
        let r = r0.translate(egui::vec2(0.0, -2.0 * spring(h)));
        let p = ui.painter();
        if o > 0.0 {
            glow(p, r, 16.0, c(t.acc), 0.9 * o);
        }
        p.rect_filled(r, 16.0, Color32::from_white_alpha((8.0 + 6.0 * h) as u8));
        p.rect_stroke(r, 16.0, Stroke::new(1.0, line()), egui::StrokeKind::Inside);
        if o > 0.0 {
            p.rect_stroke(r.expand(1.0), 17.0, Stroke::new(2.0, alpha(c(t.acc), o)), egui::StrokeKind::Inside);
        }
        let sw = Rect::from_min_size(r.min + egui::vec2(10.0, 10.0), egui::vec2(r.width() - 20.0, 46.0));
        if let Some(tex) = g.swatches.get(i) {
            p.add(egui::epaint::RectShape::filled(sw, 11.0, Color32::WHITE).with_texture(tex.id(), UV));
        }
        let dot = egui::pos2(sw.right() - 14.0, sw.bottom() - 14.0);
        p.circle_filled(dot, 8.0, c(t.bg));
        p.circle_stroke(dot, 8.0, Stroke::new(2.0, Color32::from_white_alpha(178)));
        p.text(egui::pos2(r.left() + 11.0, sw.bottom() + 13.0), egui::Align2::LEFT_CENTER, crate::i18n::t(t.name), display(13.0), text_c());
        if resp.clicked() && !on {
            sounds::play(Sound::Click);
            picked = Some(t.key);
        }
    }
    picked
}

/// Wiersz ustawień: tytuł + opis po lewej, kontrolka po prawej.
fn row(ui: &mut egui::Ui, title: &str, sub: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).font(bold(14.0)).color(text_c()));
            if !sub.is_empty() {
                ui.label(RichText::new(sub).size(12.5).color(muted_c()));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top() + 2.0, Stroke::new(1.0, line()));
    ui.add_space(8.0);
}

/// Skrót jako klawisze: [Ctrl] + [Shift] + [S].
fn keycaps(ui: &mut egui::Ui, hotkey: &str, active: bool) -> egui::Response {
    let parts: Vec<String> = if hotkey.trim().is_empty() { vec![t("brak").into()] } else { pretty_hotkey(hotkey).split(" + ").map(String::from).collect() };
    let font = bold(13.0);
    let widths: Vec<f32> = parts.iter().map(|s| ui.painter().layout_no_wrap(s.clone(), font.clone(), text_c()).size().x + 18.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + parts.len().saturating_sub(1) as f32 * 16.0;
    let w = if active { 230.0 } else { (total + 20.0).max(140.0) };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 38.0), Sense::click());
    hover_sound(ui, &resp);
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered() || active, 0.2);
    let p = ui.painter();
    p.rect_filled(rect, 12.0, Color32::from_rgba_unmultiplied(10, 4, 14, 140));
    p.rect_stroke(rect, 12.0, Stroke::new(1.0, mix(line2(), Color32::from_rgba_unmultiplied(255, 90, 150, 140), h)), egui::StrokeKind::Inside);
    if h > 0.0 {
        p.rect_stroke(rect.expand(3.0), 15.0, Stroke::new(3.0, Color32::from_rgba_unmultiplied(225, 29, 72, (36.0 * h) as u8)), egui::StrokeKind::Inside);
    }
    if active {
        let t = ctx.input(|i| i.time) as f32;
        p.text(rect.center(), egui::Align2::CENTER_CENTER, crate::i18n::t("Naciśnij skrót…  (Esc = anuluj)"), font, alpha(text_c(), 0.55 + 0.45 * (t * 4.0).sin()));
        ctx.request_repaint();
        return resp;
    }
    let mut x = rect.center().x - total / 2.0;
    for (i, (s, kw)) in parts.iter().zip(&widths).enumerate() {
        if i > 0 {
            p.text(egui::pos2(x + 8.0, rect.center().y), egui::Align2::CENTER_CENTER, "+", font.clone(), faint_c());
            x += 16.0;
        }
        let kr = Rect::from_min_size(egui::pos2(x, rect.top() + 7.0), egui::vec2(*kw, 23.0));
        p.rect_filled(kr.translate(egui::vec2(0.0, 2.0)), 6.0, Color32::from_rgb(0x08, 0x03, 0x0B));
        p.rect_filled(kr, 6.0, c(theme::mix(theme::surface_solid(), theme::current().line, 0.14)));
        p.text(kr.center(), egui::Align2::CENTER_CENTER, s, font.clone(), text_c());
        x += kw;
    }
    if resp.clicked() {
        sounds::play(Sound::Click);
    }
    resp
}

// ── Ikony menu (rysowane) ────────────────────────────────────────────────────

fn icon_texture(ctx: &egui::Context, name: &str, draw: impl FnOnce(&mut tiny_skia::Pixmap)) -> Option<TextureHandle> {
    let mut pm = tiny_skia::Pixmap::new(48, 48)?;
    draw(&mut pm);
    let rgba = pm.take_demultiplied();
    Some(ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([48, 48], &rgba), egui::TextureOptions::LINEAR))
}

fn stroke_path(pm: &mut tiny_skia::Pixmap, build: impl FnOnce(&mut tiny_skia::PathBuilder), w: f32) {
    use tiny_skia::*;
    let mut pb = PathBuilder::new();
    build(&mut pb);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(255, 255, 255, 255);
        let st = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
    }
}

fn draw_scissors(pm: &mut tiny_skia::Pixmap) {
    for (cx, cy) in [(14.0f32, 34.0f32), (34.0, 34.0)] {
        stroke_path(pm, |pb| pb.push_circle(cx, cy, 6.5), 3.6);
    }
    stroke_path(pm, |pb| {
        pb.move_to(18.5, 29.5);
        pb.line_to(36.0, 6.0);
        pb.move_to(29.5, 29.5);
        pb.line_to(12.0, 6.0);
    }, 3.6);
}

fn draw_grid(pm: &mut tiny_skia::Pixmap) {
    for (x, y) in [(8.0, 8.0), (26.0, 8.0), (8.0, 26.0), (26.0, 26.0)] {
        stroke_path(pm, |pb| {
            if let Some(r) = tiny_skia::Rect::from_xywh(x, y, 14.0, 14.0) {
                pb.push_rect(r);
            }
        }, 3.0);
    }
}

fn draw_send(pm: &mut tiny_skia::Pixmap) {
    stroke_path(pm, |pb| {
        pb.move_to(6.0, 22.0);
        pb.line_to(42.0, 6.0);
        pb.line_to(28.0, 42.0);
        pb.line_to(22.0, 26.0);
        pb.close();
        pb.move_to(22.0, 26.0);
        pb.line_to(42.0, 6.0);
    }, 3.0);
}

fn draw_gear(pm: &mut tiny_skia::Pixmap) {
    stroke_path(pm, |pb| pb.push_circle(24.0, 24.0, 7.0), 3.0);
    stroke_path(pm, |pb| {
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            pb.move_to(24.0 + a.cos() * 13.0, 24.0 + a.sin() * 13.0);
            pb.line_to(24.0 + a.cos() * 18.0, 24.0 + a.sin() * 18.0);
        }
    }, 4.0);
    stroke_path(pm, |pb| pb.push_circle(24.0, 24.0, 13.5), 3.0);
}

// ── Pomocnicze ───────────────────────────────────────────────────────────────

/// "SnapCiach_2026-12-18_21-05-00_000.png" → "18.12 · 21:05".
fn stamp_label(p: &std::path::Path) -> String {
    let name = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let parts: Vec<&str> = name.split('_').collect();
    if parts.len() >= 3 {
        let d: Vec<&str> = parts[1].split('-').collect();
        let t: Vec<&str> = parts[2].split('-').collect();
        if d.len() == 3 && t.len() >= 2 {
            return format!("{}.{} · {}:{}", d[2], d[1], t[0], t[1]);
        }
    }
    name
}

/// "alt+shift+KeyS" → "Alt + Shift + S".
pub fn pretty_hotkey(s: &str) -> String {
    if s.trim().is_empty() {
        return t("brak").into();
    }
    s.split('+')
        .map(|t| {
            let t = t.trim();
            match t.to_lowercase().as_str() {
                "ctrl" | "control" => "Ctrl".to_string(),
                "alt" | "option" => "Alt".to_string(),
                "shift" => "Shift".to_string(),
                "super" | "meta" | "cmd" | "command" => "Win".to_string(),
                "printscreen" => "PrtSc".to_string(),
                _ => t.strip_prefix("Key").or_else(|| t.strip_prefix("Digit")).unwrap_or(t).to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn key_token(k: egui::Key) -> Option<String> {
    let name = k.name();
    if name.len() == 1 {
        let ch = name.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(format!("Key{}", ch.to_ascii_uppercase()));
        }
        if ch.is_ascii_digit() {
            return Some(format!("Digit{ch}"));
        }
        return None;
    }
    if name.starts_with('F') && name[1..].parse::<u32>().is_ok_and(|n| (1..=24).contains(&n)) {
        return Some(name.to_string());
    }
    match k {
        egui::Key::Space => Some("Space".into()),
        egui::Key::Insert => Some("Insert".into()),
        egui::Key::Delete => Some("Delete".into()),
        egui::Key::Home => Some("Home".into()),
        egui::Key::End => Some("End".into()),
        egui::Key::PageUp => Some("PageUp".into()),
        egui::Key::PageDown => Some("PageDown".into()),
        _ => None,
    }
}

fn greeting() -> &'static str {
    use chrono::Timelike;
    match chrono::Local::now().hour() {
        5..=11 => t("Dzień dobry"),
        12..=17 => t("Miłego popołudnia"),
        _ => t("Dobry wieczór"),
    }
}

// ── Stan okna ────────────────────────────────────────────────────────────────

enum Msg {
    SnipDone(String),
    Toast(String),
    Thumb(PathBuf, ColorImage),
    Agent(bool),
    IconsReady,
    UpdChecked(Result<Option<update::Available>, String>),
    UpdInstalled(Result<Option<String>, String>),
    AgentVersion(String),
}

enum Upd {
    Idle,
    Checking,
    Latest,
    Available(update::Available),
    Installing,
    Done(String),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Snips,
    Send,
    Settings,
}

struct AppDraft {
    name: String,
    exe: String,
    title: String,
    open: String,
    color: [u8; 3],
    image: String,
}

impl AppDraft {
    fn from(t: &AppTarget) -> Self {
        Self { name: t.name.clone(), exe: t.exe.join(", "), title: t.title.join(", "), open: t.open.clone(), color: t.color, image: t.image.clone() }
    }
    fn to_target(&self) -> AppTarget {
        let split = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        AppTarget {
            name: self.name.trim().to_string(),
            exe: split(&self.exe),
            title: split(&self.title),
            open: self.open.trim().to_string(),
            color: self.color,
            image: self.image.clone(),
        }
    }
}

struct HistItem {
    path: PathBuf,
    tex: Option<TextureHandle>,
    loading: bool,
    born: Instant,
}

struct WinApp {
    cfg: Config,
    apps: Vec<AppDraft>,
    app_icons: HashMap<String, TextureHandle>,
    expanded_app: Option<usize>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    history: Vec<HistItem>,
    first_scan: bool,
    last_scan: Option<Instant>,
    toast: Option<(String, Instant)>,
    snipping: bool,
    binding: Option<usize>,
    autostart: bool,
    agent_ok: Option<bool>,
    dirty_at: Option<Instant>,
    hover_card: Option<(usize, Instant)>,
    zoomed: Option<usize>,
    view: View,
    view_at: Instant,
    upd: Upd,
    show_notes: bool,
    agent_version: Option<String>,
    /// Motyw, dla którego ustawiono już obwódkę okna (Windows 11).
    styled_for: Option<String>,
    g: Gfx,
    mode_icons: Vec<(SnipMode, TextureHandle)>,
    nav_icons: [Option<TextureHandle>; 3],
    logo: TextureHandle,
    scissors: Option<TextureHandle>,
    /// Logo Flint Studio: kafelek (plakietka) i sam znak (ekran powitalny).
    flint_tile: TextureHandle,
    flint_mark: TextureHandle,
    /// Ekran powitalny Flint Studio — kiedy się zaczął.
    splash: Option<Instant>,
}

/// Obrazek PNG wbudowany w program → tekstura.
fn png_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture(name, ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
}

static FLINT_TILE: &[u8] = include_bytes!("../assets/flint-studio.png");
static FLINT_MARK: &[u8] = include_bytes!("../assets/flint-studio-mark.png");
fn session_file() -> std::path::PathBuf {
    crate::config::data_dir().join("sesja")
}
fn splash_seen_file() -> std::path::PathBuf {
    crate::config::data_dir().join("powitanie")
}

/// Agent przy starcie (nie po aktualizacji) zaczyna nową sesję.
pub fn new_session() {
    let _ = std::fs::create_dir_all(crate::config::data_dir());
    let _ = std::fs::write(session_file(), crate::ipc::random_token());
}

/// Czy w tej sesji (od włączenia komputera) powitania jeszcze nie było.
fn splash_due() -> bool {
    let session = std::fs::read_to_string(session_file()).unwrap_or_default();
    let seen = std::fs::read_to_string(splash_seen_file()).unwrap_or_default();
    session.is_empty() || session.trim() != seen.trim()
}

/// Zapamiętuje, że powitanie w tej sesji już było.
fn mark_splash_seen() {
    if let Ok(session) = std::fs::read_to_string(session_file()) {
        let _ = std::fs::write(splash_seen_file(), session);
    }
}

/// Jak długo trwa ekran powitalny (sekundy).
const SPLASH_LEN: f32 = 2.0;

fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let crimson = c(theme::accent_light());
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = surface_solid_c();
    v.window_stroke = Stroke::new(1.0, line2());
    v.extreme_bg_color = Color32::from_rgba_unmultiplied(10, 4, 14, 140);
    v.faint_bg_color = surface();
    v.hyperlink_color = hot_c();
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(225, 29, 72, 115);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(text_c());
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(12);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, line());
    v.widgets.inactive.weak_bg_fill = Color32::from_white_alpha(10);
    v.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(10, 4, 14, 140);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, line2());
    v.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(20);
    v.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(10, 4, 14, 180);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 160, 210, 72));
    v.widgets.active.weak_bg_fill = c(theme::accent());
    v.widgets.active.bg_fill = c(theme::accent());
    v.widgets.active.bg_stroke = Stroke::new(1.0, crimson);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.text_edit_width = 260.0;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, bold(13.5));
        s.text_styles.insert(egui::TextStyle::Heading, display(20.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.animation_time = 0.18;
    });
}

fn load_fonts(ctx: &egui::Context) {
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("manrope", crate::fonts::MANROPE),
        ("manrope-bold", crate::fonts::MANROPE_BOLD),
        ("sora", crate::fonts::SORA),
        ("sora-light", crate::fonts::SORA_LIGHT),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fam = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, fam("manrope"));
    fonts.families.insert(FontFamily::Name("bold".into()), fam("manrope-bold"));
    fonts.families.insert(FontFamily::Name("display".into()), fam("sora"));
    fonts.families.insert(FontFamily::Name("light".into()), fam("sora-light"));
    ctx.set_fonts(fonts);
}

impl WinApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let cfg = Config::load();
        theme::set_theme(&cfg.theme);
        crate::i18n::set_lang(&cfg.lang);
        sounds::set_enabled(cfg.sounds);
        load_fonts(ctx);
        apply_style(ctx);
        let (tx, rx) = channel();

        let t = tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            let ok = ipc::ensure_agent();
            let _ = t.send(Msg::Agent(ok));
            if ok {
                if let Ok(v) = ipc::send("version", Duration::from_secs(2)) {
                    let _ = t.send(Msg::AgentVersion(v));
                }
            }
            c2.request_repaint();
        });
        let apps = cfg.apps.clone();
        let t = tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            icons::refresh(&apps, false);
            let _ = t.send(Msg::IconsReady);
            c2.request_repaint();
        });

        let mode_icons = SnipMode::ALL
            .iter()
            .filter_map(|&m| icon_texture(ctx, m.key(), |pm| mode_icon(pm, m, 24.0, 24.0, 1.6)).map(|t| (m, t)))
            .collect();
        let logo = ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([64, 64], &crate::platform::app_icon_rgba(64)), egui::TextureOptions::LINEAR);
        let dbg = std::env::var("SNAPCIACH_VIEW").unwrap_or_default();
        let view = match dbg.as_str() {
            "settings" => View::Settings,
            "send" => View::Send,
            _ => View::Snips,
        };
        let mut app = Self {
            apps: cfg.apps.iter().map(AppDraft::from).collect(),
            cfg,
            app_icons: HashMap::new(),
            expanded_app: None,
            tx,
            rx,
            history: Vec::new(),
            first_scan: true,
            last_scan: None,
            toast: None,
            snipping: false,
            binding: None,
            autostart: winutil::is_autostart(),
            agent_ok: None,
            dirty_at: None,
            hover_card: None,
            zoomed: None,
            view,
            view_at: Instant::now(),
            upd: Upd::Idle,
            show_notes: false,
            agent_version: None,
            styled_for: None,
            g: make_gfx(ctx),
            mode_icons,
            nav_icons: [icon_texture(ctx, "nav-grid", draw_grid), icon_texture(ctx, "nav-send", draw_send), icon_texture(ctx, "nav-gear", draw_gear)],
            logo,
            scissors: icon_texture(ctx, "nozyczki", draw_scissors),
            flint_tile: png_texture(ctx, "flint-tile", FLINT_TILE),
            flint_mark: png_texture(ctx, "flint-mark", FLINT_MARK),
            splash: None,
        };
        if app.cfg.splash && splash_due() && std::env::var("SNAPCIACH_VIEW").is_err() {
            app.splash = Some(Instant::now());
        }
        app.load_app_icons(ctx);
        if update::REPO.is_some() {
            app.check_updates(ctx);
        }
        app
    }

    fn load_app_icons(&mut self, ctx: &egui::Context) {
        self.app_icons.clear();
        for a in &self.apps {
            if let Some(img) = icons::load(&a.to_target()) {
                let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                self.app_icons.insert(a.name.clone(), ctx.load_texture(format!("app-{}", a.name), ci, egui::TextureOptions::LINEAR));
            }
        }
    }

    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    fn mark_dirty(&mut self) {
        self.dirty_at = Some(Instant::now());
    }

    fn mode(&self) -> SnipMode {
        SnipMode::from_key(&self.cfg.mode)
    }

    fn mode_icon(&self, m: SnipMode) -> Option<&TextureHandle> {
        self.mode_icons.iter().find(|(k, _)| *k == m).map(|(_, t)| t)
    }

    fn hotkeys_text(&self) -> String {
        let list: Vec<String> = self.cfg.hotkeys.iter().filter(|h| !h.trim().is_empty()).map(|h| pretty_hotkey(h)).collect();
        if list.is_empty() { t("brak").into() } else { list.join(&format!(" {} ", t("lub"))) }
    }

    fn go(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            self.view_at = Instant::now();
            self.zoomed = None;
            self.hover_card = None;
            self.set_binding(None);
        }
    }

    /// Pojawianie się elementu `i` po zmianie widoku (kaskada co 45 ms).
    fn appear(&self, i: usize) -> f32 {
        let t = self.view_at.elapsed().as_secs_f32() - i as f32 * 0.045;
        ease(t / 0.55)
    }

    // ── Zapis ustawień ──────────────────────────────────────────────────────

    fn save_now(&mut self) {
        self.dirty_at = None;
        self.cfg.apps = self.apps.iter().map(AppDraft::to_target).filter(|a| !a.name.is_empty()).collect();
        let mut to_save = self.cfg.clone();
        to_save.hotkeys.retain(|h| !h.trim().is_empty());
        if to_save.hotkeys.is_empty() {
            to_save.hotkeys = config::default_hotkeys();
        }
        if let Err(e) = to_save.save() {
            self.toast(tf("Nie udało się zapisać: {}", &[&e]));
            return;
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let msg = match ipc::send("reload", Duration::from_secs(5)) {
                Ok(r) if r == "ok" => t("Zapisano").to_string(),
                Ok(r) => tf("Skrót nie działa: {}", &[&r.trim_start_matches("err ")]),
                Err(_) => t("Zapisano").to_string(),
            };
            let _ = tx.send(Msg::Toast(msg));
        });
    }

    // ── Aktualizacje ────────────────────────────────────────────────────────

    fn check_updates(&mut self, ctx: &egui::Context) {
        self.upd = Upd::Checking;
        let tx = self.tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdChecked(update::check()));
            c2.request_repaint();
        });
    }

    fn install_update(&mut self, ctx: &egui::Context) {
        self.upd = Upd::Installing;
        self.show_notes = false;
        let tx = self.tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            let res = match ipc::send("update", Duration::from_secs(300)) {
                Ok(r) if r.starts_with("new ") => Ok(Some(r[4..].trim_start_matches(['v', 'V']).to_string())),
                Ok(r) if r == "latest" => Ok(None),
                Ok(r) => Err(r.trim_start_matches("err ").to_string()),
                Err(_) => update::check_and_install(),
            };
            let _ = tx.send(Msg::UpdInstalled(res));
            c2.request_repaint();
        });
    }

    // ── Wycinanie ───────────────────────────────────────────────────────────

    fn snip(&mut self, ctx: &egui::Context) {
        if self.snipping {
            return;
        }
        if self.dirty_at.is_some() {
            self.save_now();
        } else {
            let _ = self.cfg.save();
        }
        self.snipping = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        let mode = self.cfg.mode.clone();
        let tx = self.tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            let r = if ipc::ensure_agent() {
                ipc::send(&format!("snip {mode}"), Duration::from_secs(3600)).unwrap_or_else(|e| format!("err {e}"))
            } else {
                "err program w tle nie odpowiada".into()
            };
            let _ = tx.send(Msg::SnipDone(r));
            c2.request_repaint();
        });
    }

    // ── Historia ────────────────────────────────────────────────────────────

    fn scan_history(&mut self, ctx: &egui::Context) {
        if self.last_scan.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        self.last_scan = Some(Instant::now());
        let mut files: Vec<PathBuf> = std::fs::read_dir(config::history_dir())
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).collect())
            .unwrap_or_default();
        files.sort();
        files.reverse();
        if files.len() == self.history.len() && files.iter().zip(&self.history).all(|(a, b)| *a == b.path) {
            self.first_scan = false;
            return;
        }
        let mut old = std::mem::take(&mut self.history);
        let now = Instant::now();
        for (i, p) in files.into_iter().enumerate() {
            if let Some(j) = old.iter().position(|h| h.path == p) {
                self.history.push(old.swap_remove(j));
            } else {
                let born = if self.first_scan { now + Duration::from_millis(200 + 40 * i as u64) } else { now };
                self.history.push(HistItem { path: p, tex: None, loading: false, born });
            }
        }
        self.first_scan = false;
        self.zoomed = None;
        let todo: Vec<PathBuf> = self
            .history
            .iter_mut()
            .filter(|h| h.tex.is_none() && !h.loading)
            .map(|h| {
                h.loading = true;
                h.path.clone()
            })
            .collect();
        if !todo.is_empty() {
            let tx = self.tx.clone();
            let c2 = ctx.clone();
            std::thread::spawn(move || {
                for p in todo {
                    if let Ok(img) = image::open(&p) {
                        let w = 480.min(img.width()).max(1);
                        let h = ((img.height() as f32 * w as f32 / img.width().max(1) as f32).round() as u32).max(1);
                        let t = image::imageops::thumbnail(&img.to_rgba8(), w, h);
                        let ci = ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw());
                        let _ = tx.send(Msg::Thumb(p, ci));
                        c2.request_repaint();
                    }
                }
            });
        }
    }

    fn copy_file(&mut self, p: &PathBuf) {
        let res = image::open(p).map_err(|e| e.to_string()).and_then(|img| {
            let rgba = img.to_rgba8();
            let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            cb.set_image(arboard::ImageData { width: rgba.width() as usize, height: rgba.height() as usize, bytes: std::borrow::Cow::Owned(rgba.into_raw()) })
                .map_err(|e| e.to_string())
        });
        match res {
            Ok(()) => {
                sounds::play(Sound::Snip);
                self.toast(t("Skopiowano do schowka"));
            }
            Err(e) => self.toast(tf("Nie udało się skopiować: {}", &[&e])),
        }
    }

    fn save_as(&mut self, p: &PathBuf) {
        let dir = self.cfg.save_dir();
        let _ = std::fs::create_dir_all(&dir);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "SnapCiach.png".into());
        if let Some(dest) = rfd::FileDialog::new().set_title(t("Zapisz wycinek — SnapCiach")).set_directory(&dir).set_file_name(name).add_filter(t("Obraz PNG"), &["png"]).save_file() {
            match std::fs::copy(p, &dest) {
                Ok(_) => self.toast(t("Zapisano")),
                Err(e) => self.toast(tf("Błąd zapisu: {}", &[&e])),
            }
        }
    }

    // ── Tło z poświatą (jak .orb w Fernnote) ────────────────────────────────

    fn backdrop(&self, ctx: &egui::Context) {
        let p = ctx.layer_painter(egui::LayerId::background());
        let r = ctx.content_rect();
        p.rect_filled(r, 0.0, bg_c());
        let t = ctx.input(|i| i.time) as f32;
        let [violet, crimson, plum] = theme::current().orbs;
        let orb = |cx: f32, cy: f32, size: f32, col: Rgb, a: f32| {
            let rr = Rect::from_center_size(egui::pos2(cx, cy), Vec2::splat(size));
            p.image(self.g.orb.id(), rr, UV, alpha(c(col), a));
        };
        let s = |period: f32| (t / period * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        orb(r.left() + 150.0 + 140.0 * s(26.0), r.top() + 90.0 + 90.0 * s(29.0), 900.0 + 100.0 * s(26.0), violet, 0.45);
        orb(r.right() - 120.0 - 120.0 * s(30.0), r.bottom() - 60.0 - 70.0 * s(33.0), 820.0 + 110.0 * s(30.0), crimson, 0.32);
        orb(r.left() + r.width() * 0.55 - 200.0 * s(34.0), r.top() + r.height() * 0.45 + 120.0 * s(31.0), 560.0, plum, 0.16);
    }

    // ── Pasek tytułu (jak w Ferrnote) ───────────────────────────────────────

    fn titlebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let bw = 46.0;
        let controls = Rect::from_min_max(egui::pos2(full.right() - bw * 3.0, full.top()), full.max);

        // Przeciąganie okna (cały pasek poza przyciskami), podwójny klik = maksymalizuj.
        let drag_rect = Rect::from_min_max(full.min, egui::pos2(controls.left(), full.bottom()));
        let drag = ui.interact(drag_rect, Id::unique("tytul-drag"), Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }

        let p = ui.painter().clone();
        // Logo i nazwa.
        let lr = Rect::from_center_size(egui::pos2(full.left() + 27.0, full.center().y), Vec2::splat(20.0));
        p.add(egui::epaint::RectShape::filled(lr, 5.0, Color32::WHITE).with_texture(self.logo.id(), UV));
        p.text(egui::pos2(lr.right() + 9.0, full.center().y), egui::Align2::LEFT_CENTER, "SnapCiach", display(13.5), alpha(text_c(), 0.92));

        // Pole na środku (jak wyszukiwarka w Ferrnote) — skrót do wycinania.
        let pw = (full.width() * 0.34).clamp(260.0, 560.0);
        let pill = Rect::from_center_size(egui::pos2(full.center().x, full.center().y + 1.0), egui::vec2(pw, 28.0));
        let presp = ui.interact(pill, Id::unique("tytul-pill"), Sense::click());
        hover_sound(ui, &presp);
        let h = ctx.animate_bool_with_time(presp.id, presp.hovered(), 0.25);
        glow(&p, pill, 14.0, c(theme::accent_light()), 0.35 * h);
        p.rect_filled(pill, 14.0, Color32::from_white_alpha((6.0 + 8.0 * h) as u8));
        let acc = theme::current().acc;
        p.rect_stroke(pill, 14.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(acc.0, acc.1, acc.2, (80.0 + 70.0 * h) as u8)), egui::StrokeKind::Inside);
        if let Some(sc) = &self.scissors {
            let ir = Rect::from_center_size(egui::pos2(pill.left() + 18.0, pill.center().y), Vec2::splat(13.0));
            p.image(sc.id(), ir, UV, mix(faint_c(), hot_c(), h));
        }
        let hint = if self.snipping { t("Wycinam…").to_string() } else { tf("Wytnij  ·  {}", &[&self.hotkeys_text()]) };
        p.text(egui::pos2(pill.left() + 32.0, pill.center().y), egui::Align2::LEFT_CENTER, hint, FontId::proportional(12.5), mix(faint_c(), text_c(), h));
        if presp.on_hover_text(t("Kliknij, żeby wyciąć")).clicked() && !self.snipping {
            sounds::play(Sound::Click);
            self.snip(&ctx);
        }

        // Przyciski okna: minimalizuj, maksymalizuj, zamknij.
        for (i, kind) in [0u8, 1, 2].into_iter().enumerate() {
            let r = Rect::from_min_size(egui::pos2(controls.left() + i as f32 * bw, full.top()), egui::vec2(bw, full.height()));
            let resp = ui.interact(r, Id::unique(("okno-btn", i)), Sense::click());
            let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.15);
            let bgc = if kind == 2 { Color32::from_rgba_unmultiplied(225, 29, 72, (230.0 * h) as u8) } else { Color32::from_white_alpha((20.0 * h) as u8) };
            if h > 0.0 {
                p.rect_filled(r, 0.0, bgc);
            }
            let col = if kind == 2 { mix(muted_c(), Color32::WHITE, h) } else { mix(muted_c(), text_c(), h) };
            let st = Stroke::new(1.1, col);
            let cc = r.center();
            match kind {
                0 => {
                    p.hline((cc.x - 5.0)..=(cc.x + 5.0), cc.y, st);
                }
                1 => {
                    if maximized {
                        p.rect_stroke(Rect::from_center_size(cc + egui::vec2(-1.5, 1.5), Vec2::splat(8.0)), 1.5, st, egui::StrokeKind::Middle);
                        p.line_segment([cc + egui::vec2(-1.0, -4.0), cc + egui::vec2(4.0, -4.0)], st);
                        p.line_segment([cc + egui::vec2(4.0, -4.0), cc + egui::vec2(4.0, 1.0)], st);
                    } else {
                        p.rect_stroke(Rect::from_center_size(cc, Vec2::splat(10.0)), 1.5, st, egui::StrokeKind::Middle);
                    }
                }
                _ => {
                    p.line_segment([cc + egui::vec2(-5.0, -5.0), cc + egui::vec2(5.0, 5.0)], st);
                    p.line_segment([cc + egui::vec2(5.0, -5.0), cc + egui::vec2(-5.0, 5.0)], st);
                }
            }
            if resp.clicked() {
                match kind {
                    0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                    _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
        }
    }

    /// Zmiana rozmiaru okna od krawędzi (okno nie ma systemowej ramki).
    fn resize_edges(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let Some(pos) = ctx.pointer_hover_pos() else { return };
        let r = ctx.content_rect();
        let m = 6.0;
        let (l, rt, t, b) = (pos.x - r.left() < m, r.right() - pos.x < m, pos.y - r.top() < m, r.bottom() - pos.y < m);
        use egui::viewport::ResizeDirection as D;
        let dir = match (l, rt, t, b) {
            (true, _, true, _) => Some(D::NorthWest),
            (_, true, true, _) => Some(D::NorthEast),
            (true, _, _, true) => Some(D::SouthWest),
            (_, true, _, true) => Some(D::SouthEast),
            (true, ..) => Some(D::West),
            (_, true, ..) => Some(D::East),
            (_, _, true, _) => Some(D::North),
            (_, _, _, true) => Some(D::South),
            _ => None,
        };
        let Some(dir) = dir else { return };
        let icon = match dir {
            D::West | D::East => egui::CursorIcon::ResizeHorizontal,
            D::North | D::South => egui::CursorIcon::ResizeVertical,
            D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
            D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }

    // ── Menu po lewej ───────────────────────────────────────────────────────

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(6.0);

        let items = [(View::Snips, t("Wycinki"), 0usize), (View::Send, t("Wyślij do"), 1), (View::Settings, t("Ustawienia"), 2)];
        let item_h = 44.0;
        let top = ui.cursor().top();
        let w = ui.available_width();
        let idx = items.iter().position(|(v, _, _)| *v == self.view).unwrap_or(0) as f32;
        // Pigułka przesuwa się „na sprężynce”.
        let target_id = Id::unique("nav-target");
        let (from, start) = ctx.data_mut(|d| d.get_temp::<(f32, f64)>(target_id)).unwrap_or((idx, 0.0));
        let now = ctx.input(|i| i.time);
        let prev_idx = ctx.data_mut(|d| d.get_temp::<f32>(Id::unique("nav-idx"))).unwrap_or(idx);
        let (from, start) = if prev_idx != idx {
            let cur = from + (prev_idx - from) * spring(((now - start) as f32 / 0.55).min(1.0));
            (cur, now)
        } else {
            (from, start)
        };
        ctx.data_mut(|d| {
            d.insert_temp(target_id, (from, start));
            d.insert_temp(Id::unique("nav-idx"), idx);
        });
        let k = ((now - start) as f32 / 0.55).min(1.0);
        let pos = from + (idx - from) * spring(k);
        if k < 1.0 {
            ctx.request_repaint();
        }
        let pill = Rect::from_min_size(egui::pos2(ui.cursor().left(), top + pos * (item_h + 4.0)), egui::vec2(w, item_h));
        {
            let p = ui.painter();
            glow(p, pill, 14.0, c(theme::accent_light()), 0.55);
            grad_fill(p, &self.g, pill, 14.0, Color32::from_white_alpha(52));
            p.rect_stroke(pill, 14.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 120, 190, 41)), egui::StrokeKind::Inside);
            let bar = Rect::from_min_max(egui::pos2(pill.left(), pill.top() + 11.0), egui::pos2(pill.left() + 3.0, pill.bottom() - 11.0));
            glow(p, bar, 2.0, c(theme::accent_light()), 1.2);
            grad_fill(p, &self.g, bar, 1.5, Color32::WHITE);
        }
        for (i, (v, label, ic)) in items.into_iter().enumerate() {
            let r = Rect::from_min_size(egui::pos2(ui.cursor().left(), top + i as f32 * (item_h + 4.0)), egui::vec2(w, item_h));
            let resp = ui.interact(r, Id::unique(("nav", i)), Sense::click());
            hover_sound(ui, &resp);
            let active = v == self.view;
            let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.25);
            let a = ctx.animate_bool_with_time(resp.id.with("a"), active, 0.3);
            let col = mix(mix(muted_c(), text_c(), h), text_c(), a);
            let p = ui.painter();
            if let Some(t) = &self.nav_icons[ic] {
                let s = 19.0 * (1.0 + 0.08 * a);
                let icol = mix(col, hot_c(), a);
                p.image(t.id(), Rect::from_center_size(egui::pos2(r.left() + 24.0, r.center().y), Vec2::splat(s)), UV, icol);
            }
            p.text(egui::pos2(r.left() + 45.0, r.center().y), egui::Align2::LEFT_CENTER, label, bold(14.0), col);
            if i == 0 && !self.history.is_empty() {
                let txt = format!("{}", self.history.len());
                let g = p.layout_no_wrap(txt, bold(11.0), hot_c());
                let br = Rect::from_min_size(egui::pos2(r.right() - 14.0 - g.size().x - 16.0, r.center().y - 9.0), egui::vec2(g.size().x + 16.0, 18.0));
                p.rect_filled(br, 9.0, Color32::from_rgba_unmultiplied(225, 29, 72, 51));
                p.galley(br.center() - g.size() / 2.0, g, Color32::WHITE);
            }
            if resp.clicked() {
                sounds::play(Sound::Click);
                self.go(v);
            }
        }
        ui.allocate_space(egui::vec2(w, 3.0 * (item_h + 4.0)));

        // Stopka menu (aktualizacje, status, wersja) przyklejona do dołu:
        // wysokość mierzymy i zapamiętujemy z poprzedniej klatki.
        let foot_id = Id::unique("foot-h");
        let foot_h = ctx.data_mut(|d| d.get_temp::<f32>(foot_id)).unwrap_or(200.0);
        ui.add_space((ui.available_height() - foot_h).max(0.0));
        let start = ui.cursor().top();
        {
            self.update_card(ui);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (dot, text) = match self.agent_ok {
                    Some(true) => (GREEN, t("Działa w tle · skróty aktywne")),
                    Some(false) => (Color32::from_rgb(0xE1, 0x1D, 0x48), t("Program w tle nie odpowiada")),
                    None => (faint_c(), t("Uruchamiam…")),
                };
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 12.0), Sense::hover());
                let pulse = 0.5 + 0.5 * ((ctx.input(|i| i.time) as f32) * 2.0).sin().abs();
                ui.painter().circle_filled(r.center(), 5.5, alpha(dot, 0.25 * pulse));
                ui.painter().circle_filled(r.center(), 3.5, dot);
                ui.add(egui::Label::new(RichText::new(text).size(11.5).color(muted_c())).truncate());
            });
            ui.add_space(6.0);
            self.flint_badge(ui);
        }
        let h = ui.cursor().top() - start;
        if (h - foot_h).abs() > 0.5 {
            ctx.data_mut(|d| d.insert_temp(foot_id, h));
            ctx.request_repaint();
        }
    }

    /// Plakietka „Flint Studio” — SnapCiach jest częścią Flint Studio.
    /// Klik pokazuje jeszcze raz ekran powitalny.
    fn flint_badge(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let w = ui.max_rect().width().min(ui.available_width());
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 46.0), Sense::click());
        hover_sound(ui, &resp);
        let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.25);
        let p = ui.painter();
        let violet = Color32::from_rgb(0x9b, 0x5c, 0xff);
        glow(p, r, 13.0, violet, 0.5 * h);
        p.rect_filled(r, 13.0, Color32::from_white_alpha((5.0 + 7.0 * h) as u8));
        p.rect_stroke(r, 13.0, Stroke::new(1.0, mix(line(), alpha(violet, 0.6), h)), egui::StrokeKind::Inside);
        let s = 30.0 * (1.0 + 0.06 * h);
        let ir = Rect::from_center_size(egui::pos2(r.left() + 25.0, r.center().y), Vec2::splat(s));
        p.add(egui::epaint::RectShape::filled(ir, 8.0, Color32::WHITE).with_texture(self.flint_tile.id(), UV));
        let x = ir.right() + 10.0;
        p.text(egui::pos2(x, r.center().y - 8.0), egui::Align2::LEFT_CENTER, "Flint Studio", bold(13.0), mix(alpha(text_c(), 0.9), Color32::WHITE, h));
        p.text(egui::pos2(x, r.center().y + 9.0), egui::Align2::LEFT_CENTER, format!("SnapCiach {}", update::VERSION), FontId::proportional(11.0), faint_c());
        if resp.on_hover_text(t("Część Flint Studio")).clicked() {
            sounds::play(Sound::Click);
            self.splash = Some(Instant::now());
        }
    }

    /// Karta aktualizacji w stopce menu (jak „Następny dzwonek” w Fernnote).
    fn update_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(av) = self.agent_version.clone().filter(|v| update::is_newer(v, update::VERSION)) {
            if !matches!(self.upd, Upd::Done(_)) {
                self.upd = Upd::Done(av);
            }
        }
        let time = ctx.input(|i| i.time) as f32;
        let highlight = matches!(self.upd, Upd::Available(_) | Upd::Done(_));
        let resp = egui::Frame::new()
            .fill(surface())
            .stroke(Stroke::new(1.0, if highlight { alpha(c(theme::accent_light()), 0.35 + 0.2 * (time * 2.5).sin().abs()) } else { line() }))
            .corner_radius(18)
            .inner_margin(14)
            .show(ui, |ui| {
              ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(t("AKTUALIZACJE")).font(bold(10.5)).color(faint_c()).extra_letter_spacing(1.3));
                let g = &self.g.clone();
                match &self.upd {
                    Upd::Idle | Upd::Latest | Upd::Error(_) => {
                        let (title, sub) = match &self.upd {
                            Upd::Latest => (t("Masz najnowszą").to_string(), tf("Wersja {}", &[&update::VERSION])),
                            Upd::Error(e) => (t("Nie udało się").to_string(), e.clone()),
                            _ => (tf("Wersja {}", &[&update::VERSION]), t("Sprawdzam po otwarciu okna").to_string()),
                        };
                        ui.label(RichText::new(title).font(display(15.0)));
                        ui.label(RichText::new(sub).size(12.0).color(muted_c()));
                        ui.add_space(4.0);
                        if button(ui, g, t("Sprawdź aktualizacje"), None, egui::vec2(ui.available_width(), 30.0), Kind::Normal).clicked() {
                            self.check_updates(&ctx);
                        }
                    }
                    Upd::Checking => {
                        let dots = ".".repeat(1 + (time * 3.0) as usize % 3);
                        ui.label(RichText::new(format!("Sprawdzam{dots}")).font(display(15.0)));
                        ui.label(RichText::new(t("Łączę się z GitHubem")).size(12.0).color(muted_c()));
                        ctx.request_repaint_after(Duration::from_millis(120));
                    }
                    Upd::Available(a) => {
                        let a = a.clone();
                        ui.label(RichText::new(tf("Nowa wersja {}", &[&a.version])).font(display(15.0)));
                        ui.label(RichText::new(t("Gotowa do pobrania")).size(12.0).color(muted_c()));
                        ui.add_space(4.0);
                        if button(ui, g, t("Zainstaluj"), None, egui::vec2(ui.available_width(), 32.0), Kind::Primary).clicked() {
                            self.install_update(&ctx);
                        }
                        if button(ui, g, if self.show_notes { t("Ukryj zmiany") } else { t("Co nowego?") }, None, egui::vec2(ui.available_width(), 28.0), Kind::Ghost).clicked() {
                            self.show_notes = !self.show_notes;
                        }
                        ctx.request_repaint_after(Duration::from_millis(60));
                    }
                    Upd::Installing => {
                        ui.label(RichText::new(t("Instaluję…")).font(display(15.0)));
                        ui.add_space(4.0);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 3.0, Color32::from_white_alpha(20));
                        let x = (time * 0.8).fract();
                        let seg = Rect::from_min_size(egui::pos2(r.left() + (r.width() - 60.0) * x, r.top()), egui::vec2(60.0, r.height()));
                        grad_fill(p, g, seg, 3.0, Color32::WHITE);
                        ui.label(RichText::new(t("Pobieram nową wersję")).size(12.0).color(muted_c()));
                        ctx.request_repaint_after(Duration::from_millis(30));
                    }
                    Upd::Done(v) => {
                        let v = v.clone();
                        ui.label(RichText::new(tf("Gotowe: {}", &[&v])).font(display(15.0)));
                        ui.label(RichText::new(t("Uruchom okno ponownie")).size(12.0).color(muted_c()));
                        ui.add_space(4.0);
                        if button(ui, g, t("Uruchom ponownie"), None, egui::vec2(ui.available_width(), 32.0), Kind::Primary).clicked() {
                            update::restart_window();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
              });
            })
            .response;
        // Lista zmian obok karty.
        let t = ctx.animate_bool_with_time(Id::unique("notes"), self.show_notes, 0.25);
        if t > 0.01 {
            if let Upd::Available(a) = &self.upd {
                let a = a.clone();
                let pos = egui::pos2(resp.rect.right() + 12.0 + 10.0 * (1.0 - ease(t)), resp.rect.bottom() - 220.0);
                egui::Area::new(Id::unique("notes-area")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
                    ui.set_opacity(t);
                    egui::Frame::new().fill(surface_solid_c()).corner_radius(18).stroke(Stroke::new(1.0, alpha(c(theme::accent_light()), 0.4))).inner_margin(18).show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.label(RichText::new(tf("Co nowego w {}", &[&a.version])).font(display(16.0)));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                            let notes = if a.notes.is_empty() { crate::i18n::t("Poprawki i ulepszenia.").to_string() } else { a.notes.clone() };
                            for line in notes.lines() {
                                let l = line.trim();
                                if l.is_empty() || l.starts_with("Pobierz") {
                                    continue;
                                }
                                ui.label(RichText::new(format!("•  {}", l.trim_start_matches(['-', '*', '#']).trim())).color(text_c()));
                            }
                        });
                    });
                });
            }
        }
    }

    // ── Nagłówek widoku ─────────────────────────────────────────────────────

    fn view_head(&mut self, ui: &mut egui::Ui, title: &str, sub: &str, with_snip: bool) {
        let ctx = ui.ctx().clone();
        let a = self.appear(0);
        ui.add_space(8.0 + (1.0 - a) * 14.0);
        ui.horizontal(|ui| {
            ui.set_opacity(a);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(20.0)).corner_radius(5));
                    ui.label(RichText::new(greeting()).font(bold(13.5)).color(muted_c()));
                });
                ui.label(RichText::new(title).font(display(38.0)).color(text_c()));
                ui.label(RichText::new(sub).size(14.0).color(muted_c()));
            });
            if !with_snip {
                // Zegar jak w Fernnote.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    use chrono::Timelike;
                    let now = chrono::Local::now();
                    ui.label(RichText::new(format!("{:02}", now.second())).font(light(20.0)).color(faint_c()));
                    ui.label(RichText::new(format!("{:02}:{:02}", now.hour(), now.minute())).font(light(54.0)).color(text_c()));
                    ctx.request_repaint_after(Duration::from_millis(500));
                });
            }
            if with_snip {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let sc = self.scissors.clone();
                    let label = if self.snipping { t("Wycinam…") } else { t("Wytnij") };
                    if button(ui, &self.g, label, sc.as_ref(), egui::vec2(170.0, 48.0), Kind::Primary).on_hover_text(tf("Skrót: {}", &[&self.hotkeys_text()])).clicked() && !self.snipping {
                        self.snip(&ctx);
                    }
                });
            }
        });
        ui.add_space(12.0);
    }

    // ── Widok: Wycinki ──────────────────────────────────────────────────────

    fn view_snips(&mut self, ui: &mut egui::Ui) {
        let sub = tf("{} · skrót: {}", &[&crate::i18n::snips_count(self.history.len()), &self.hotkeys_text()]);
        self.view_head(ui, t("Wycinki"), &sub, true);
        // Tryby jako chipy.
        let a = self.appear(1);
        ui.horizontal(|ui| {
            ui.set_opacity(a);
            ui.spacing_mut().item_spacing.x = 8.0;
            let current = self.mode();
            for m in SnipMode::ALL {
                let ic = self.mode_icon(m).cloned();
                if chip(ui, &self.g, m.label(), ic.as_ref(), m == current).on_hover_text(m.hint()).clicked() {
                    self.cfg.mode = m.key().to_string();
                    let _ = self.cfg.save();
                }
            }
        });
        ui.add_space(14.0);

        let avail = ui.available_rect_before_wrap();
        let right_w = (avail.width() * 0.32).clamp(290.0, 380.0);
        let gap = 16.0;
        let left = Rect::from_min_max(avail.min, egui::pos2(avail.right() - right_w - gap, avail.bottom()));
        let right = Rect::from_min_max(egui::pos2(avail.right() - right_w, avail.top()), avail.max);

        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left));
        let a2 = self.appear(2);
        lui.set_opacity(a2);
        let g = &self.g.clone();
        card(&mut lui, g, t("Ostatnie wycinki"), a2, |ui| {
            ui.set_min_height((left.height() - 60.0).max(200.0));
            self.history_grid(ui);
        });

        let mut rui_outer = ui.new_child(egui::UiBuilder::new().max_rect(right));
        egui::ScrollArea::vertical().id_salt("prawa-kolumna").auto_shrink([false, false]).show(&mut rui_outer, |rui| {
        rui.set_width(right.width() - 8.0);
        let a3 = self.appear(3);
        card(rui, g, t("Skróty"), a3, |ui| {
            ui.set_width(ui.available_width());
            for h in self.cfg.hotkeys.clone().iter().filter(|h| !h.trim().is_empty()) {
                keycaps(ui, h, false);
            }
            if button(ui, g, t("Zmień skróty"), None, egui::vec2(ui.available_width(), 30.0), Kind::Ghost).clicked() {
                self.go(View::Settings);
            }
        });
        rui.add_space(gap);
        let a4 = self.appear(4);
        card(rui, g, t("Wyślij do"), a4, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("Po zaznaczeniu wybierz aplikację w panelu — wklei, Enter dajesz Ty.")).size(12.5).color(muted_c()));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for a in &self.apps {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.2);
                    let rr = Rect::from_center_size(r.center(), Vec2::splat(34.0 + 4.0 * hv));
                    let p = ui.painter();
                    glow(p, rr, 10.0, Color32::from_rgb(a.color[0], a.color[1], a.color[2]), hv);
                    if let Some(t) = self.app_icons.get(&a.name) {
                        p.image(t.id(), rr, UV, Color32::WHITE);
                    } else {
                        p.rect_filled(rr, 10.0, Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                        let letter: String = a.name.chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
                        p.text(rr.center(), egui::Align2::CENTER_CENTER, letter, display(15.0), Color32::WHITE);
                    }
                    resp.on_hover_text(&a.name);
                }
            });
            if button(ui, g, t("Edytuj aplikacje"), None, egui::vec2(ui.available_width(), 30.0), Kind::Ghost).clicked() {
                self.go(View::Send);
            }
        });
        rui.add_space(gap);
        let a5 = self.appear(5);
        card(rui, g, t("Szybkie ustawienia"), a5, |ui| {
            ui.set_width(ui.available_width());
            let mut changed = false;
            row(ui, t("Kopiuj od razu"), t("po zaznaczeniu obszaru"), |ui| changed |= switch(ui, g, &mut self.cfg.auto_copy));
            row(ui, t("Dźwięki"), t("kliknięcia i „ciach”"), |ui| {
                if switch(ui, g, &mut self.cfg.sounds) {
                    sounds::set_enabled(self.cfg.sounds);
                    changed = true;
                }
            });
            if changed {
                self.mark_dirty();
            }
        });
        });
    }

    fn history_grid(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.history.is_empty() {
            ui.add_space(50.0);
            ui.vertical_centered(|ui| {
                if let Some(sc) = &self.scissors {
                    ui.add(egui::Image::new(sc).fit_to_exact_size(Vec2::splat(56.0)).tint(alpha(c(theme::accent_light()), 0.45)));
                }
                ui.add_space(6.0);
                ui.label(RichText::new(t("Pusto i spokojnie")).font(display(16.0)).color(muted_c()));
                ui.label(RichText::new(tf("Kliknij „Wytnij” albo naciśnij {}", &[&self.hotkeys_text()])).size(13.0).color(faint_c()));
            });
            return;
        }
        let pointer = ctx.pointer_hover_pos();
        let area_rect = ui.available_rect_before_wrap();
        let card_sz = egui::vec2(170.0, 110.0);
        let gap = 14.0;
        let cols = ((area_rect.width() + gap) / (card_sz.x + gap)).floor().max(1.0) as usize;
        let cw = (area_rect.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_sz = egui::vec2(cw, cw * 0.64);
        let mut rects: Vec<Rect> = Vec::new();
        let mut action: Option<(usize, &'static str)> = None;
        let g = &self.g.clone();

        let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let rows = self.history.len().div_ceil(cols);
            let (grid, _) = ui.allocate_exact_size(egui::vec2(area_rect.width(), rows as f32 * (card_sz.y + 26.0 + gap)), Sense::hover());
            for (i, h) in self.history.iter().enumerate() {
                let (col, rw) = (i % cols, i / cols);
                let r = Rect::from_min_size(grid.min + egui::vec2(col as f32 * (card_sz.x + gap), rw as f32 * (card_sz.y + 26.0 + gap)), card_sz);
                rects.push(r);
                let resp = ui.interact(r, Id::unique(("card", &h.path)), Sense::click());
                hover_sound(ui, &resp);
                let p = ui.painter();
                let now = Instant::now();
                let a = if now < h.born { 0.0 } else { ease(now.saturating_duration_since(h.born).as_secs_f32() / 0.5) };
                if a < 1.0 {
                    ctx.request_repaint();
                }
                let hov = ctx.animate_bool_with_time(resp.id, resp.hovered() || self.zoomed == Some(i), 0.25);
                let rr = Rect::from_center_size(r.center() - egui::vec2(0.0, hov * 3.0 + (1.0 - a) * 16.0), r.size() * (0.94 + 0.06 * a) * (1.0 + 0.025 * hov));
                glow(p, rr, 14.0, c(theme::accent_light()), hov * 1.2 * a);
                p.rect_filled(rr, 14.0, alpha(Color32::from_rgb(0x12, 0x08, 0x17), a));
                if let Some(t) = &h.tex {
                    let inner = rr.shrink(6.0);
                    let ts = t.resolution_vec2();
                    let k = (inner.width() / ts.x).min(inner.height() / ts.y);
                    p.add(egui::epaint::RectShape::filled(Rect::from_center_size(inner.center(), ts * k), 9.0, alpha(Color32::WHITE, a)).with_texture(t.id(), UV));
                } else {
                    p.text(rr.center(), egui::Align2::CENTER_CENTER, "…", display(18.0), faint_c());
                }
                if hov > 0.0 {
                    let sr = rr.expand(0.5);
                    p.add(egui::epaint::RectShape::stroke(sr, 14.0, Stroke::new(1.5, alpha(c(theme::accent_light()), hov * a)), egui::StrokeKind::Outside));
                } else {
                    p.rect_stroke(rr, 14.0, Stroke::new(1.0, alpha(line2(), a)), egui::StrokeKind::Inside);
                }
                p.text(egui::pos2(r.left() + 4.0, r.bottom() + 8.0), egui::Align2::LEFT_TOP, stamp_label(&h.path), bold(12.0), alpha(mix(faint_c(), text_c(), hov), a));
                if resp.double_clicked() {
                    action = Some((i, "open"));
                } else if resp.clicked() {
                    action = Some((i, "copy"));
                }
                resp.context_menu(|ui| {
                    for (label, act) in [(t("Kopiuj"), "copy"), (t("Otwórz"), "open"), (t("Zapisz jako…"), "saveas"), (t("Pokaż w folderze"), "folder"), (t("Usuń"), "delete")] {
                        if ui.button(label).clicked() {
                            action = Some((i, act));
                            ui.close();
                        }
                    }
                });
            }
        });
        let clip = scroll.inner_rect;
        let zoom_rect = |r: Rect| -> Rect {
            let big = Rect::from_center_size(r.center(), r.size() * 1.8);
            let dx = (clip.left() + 4.0 - big.left()).max(0.0) - (big.right() - clip.right() + 4.0).max(0.0);
            let dy = (clip.top() + 4.0 - big.top()).max(0.0) - (big.bottom() - clip.bottom() + 4.0).max(0.0);
            big.translate(egui::vec2(dx, dy))
        };
        let in_zoom = self.zoomed.and_then(|z| rects.get(z).map(|r| zoom_rect(*r))).is_some_and(|zr| pointer.is_some_and(|p| zr.contains(p)));
        if !in_zoom {
            let under = pointer.and_then(|p| rects.iter().position(|r| r.contains(p) && clip.contains(p)));
            match (under, self.hover_card) {
                (Some(i), Some((j, t0))) if i == j => {
                    if t0.elapsed() > Duration::from_millis(450) {
                        self.zoomed = Some(i);
                    } else {
                        ctx.request_repaint_after(Duration::from_millis(30));
                    }
                }
                (Some(i), _) => {
                    self.hover_card = Some((i, Instant::now()));
                    self.zoomed = None;
                    ctx.request_repaint_after(Duration::from_millis(30));
                }
                (None, _) => {
                    self.hover_card = None;
                    self.zoomed = None;
                }
            }
        }
        for (i, r) in rects.iter().enumerate() {
            let z = ctx.animate_bool_with_time(Id::unique(("zoom", i)), self.zoomed == Some(i), 0.22);
            if z <= 0.01 {
                continue;
            }
            let zr = zoom_rect(*r);
            let ez = ease(z);
            let rect = Rect::from_min_max(r.min + (zr.min - r.min) * ez, r.max + (zr.max - r.max) * ez);
            let tex = self.history.get(i).and_then(|h| h.tex.clone());
            egui::Area::new(Id::unique(("zoom-area", i))).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
                let (zrect, zresp) = ui.allocate_exact_size(rect.size(), Sense::click());
                let p = ui.painter();
                p.rect_filled(zrect.translate(egui::vec2(0.0, 14.0)).expand(6.0), 22.0, alpha(Color32::BLACK, 0.5 * z));
                glow(p, zrect, 18.0, c(theme::accent_light()), 1.5 * z);
                p.rect_filled(zrect, 18.0, surface_solid_c());
                if let Some(t) = &tex {
                    let mut inner = zrect.shrink(10.0);
                    inner.max.y -= 42.0 * z;
                    let ts = t.resolution_vec2();
                    let k = (inner.width() / ts.x).min(inner.height() / ts.y);
                    p.add(egui::epaint::RectShape::filled(Rect::from_center_size(inner.center(), ts * k), 10.0, Color32::WHITE).with_texture(t.id(), UV));
                }
                p.rect_stroke(zrect, 18.0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 120, 190, 90)), egui::StrokeKind::Inside);
                if zresp.double_clicked() {
                    action = Some((i, "open"));
                } else if zresp.clicked() {
                    action = Some((i, "copy"));
                }
                if z > 0.6 {
                    let bar = Rect::from_min_max(egui::pos2(zrect.left() + 10.0, zrect.bottom() - 42.0), egui::pos2(zrect.right() - 10.0, zrect.bottom() - 9.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    child.set_opacity(((z - 0.6) / 0.4).clamp(0.0, 1.0));
                    child.spacing_mut().item_spacing.x = 6.0;
                    let w = (bar.width() - 18.0) / 4.0;
                    for (label, act, kind) in [(t("Kopiuj"), "copy", Kind::Primary), (t("Zapisz"), "saveas", Kind::Normal), (t("Otwórz"), "open", Kind::Normal), (t("Usuń"), "delete", Kind::Danger)] {
                        if button(&mut child, g, label, None, egui::vec2(w, 32.0), kind).clicked() {
                            action = Some((i, act));
                        }
                    }
                }
            });
        }
        if let Some((i, a)) = action {
            let Some(p) = self.history.get(i).map(|h| h.path.clone()) else { return };
            match a {
                "copy" => self.copy_file(&p),
                "open" => crate::platform::open_file_default(&p),
                "saveas" => self.save_as(&p),
                "folder" => crate::platform::show_in_folder(&p),
                "delete" => {
                    let _ = std::fs::remove_file(&p);
                    self.history.remove(i);
                    self.zoomed = None;
                    self.hover_card = None;
                    self.toast(t("Usunięto"));
                }
                _ => {}
            }
        }
    }

    // ── Widok: Wyślij do ────────────────────────────────────────────────────

    fn view_send(&mut self, ui: &mut egui::Ui) {
        self.view_head(ui, t("Wyślij do"), t("Aplikacje w panelu po zaznaczeniu — SnapCiach wkleja, Enter dajesz Ty"), false);
        let g = &self.g.clone();
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(760.0);
            let a = self.appear(1);
            card(ui, g, t("Aplikacje"), a, |ui| {
                ui.set_width(ui.available_width());
                let mut remove = None;
                let mut swap = None;
                let mut changed = false;
                let mut pick_image: Option<usize> = None;
                let mut clear_image: Option<usize> = None;
                let n = self.apps.len();
                for i in 0..n {
                    let expanded = self.expanded_app == Some(i);
                    egui::Frame::new().fill(Color32::from_white_alpha(6)).corner_radius(14).inner_margin(egui::Margin::symmetric(12, 8)).stroke(Stroke::new(1.0, line())).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Ikonka — kliknij, żeby wybrać własny obrazek.
                            let (ir, iresp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                            hover_sound(ui, &iresp);
                            let hv = ctx.animate_bool_with_time(iresp.id, iresp.hovered(), 0.2);
                            let a = &self.apps[i];
                            let rr = Rect::from_center_size(ir.center(), Vec2::splat(36.0 + 2.0 * hv));
                            glow(ui.painter(), rr, 10.0, Color32::from_rgb(a.color[0], a.color[1], a.color[2]), hv * 0.9);
                            if let Some(t) = self.app_icons.get(&a.name) {
                                ui.painter().add(egui::epaint::RectShape::filled(rr, 10.0, Color32::WHITE).with_texture(t.id(), UV));
                            } else {
                                ui.painter().rect_filled(rr, 10.0, Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                                let letter: String = a.name.chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
                                ui.painter().text(rr.center(), egui::Align2::CENTER_CENTER, letter, display(16.0), Color32::WHITE);
                            }
                            if hv > 0.01 {
                                ui.painter().rect_filled(rr, 10.0, Color32::from_black_alpha((140.0 * hv) as u8));
                                ui.painter().text(rr.center(), egui::Align2::CENTER_CENTER, t("Zmień"), bold(10.5), alpha(Color32::WHITE, hv));
                            }
                            if iresp.on_hover_text(t("Wybierz własny obrazek")).clicked() {
                                pick_image = Some(i);
                            }
                            if ui.add(egui::TextEdit::singleline(&mut self.apps[i].name).font(bold(14.5)).frame(egui::Frame::NONE).desired_width(180.0)).changed() {
                                changed = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if button(ui, g, t("Usuń"), None, egui::vec2(58.0, 30.0), Kind::Danger).clicked() {
                                    remove = Some(i);
                                }
                                if button(ui, g, if expanded { t("Zwiń") } else { t("Szczegóły") }, None, egui::vec2(88.0, 30.0), Kind::Ghost).clicked() {
                                    self.expanded_app = if expanded { None } else { Some(i) };
                                }
                                if i > 0 && button(ui, g, t("Wyżej"), None, egui::vec2(62.0, 30.0), Kind::Ghost).clicked() {
                                    swap = Some((i - 1, i));
                                }
                            });
                        });
                        let open = ctx.animate_bool_with_time(Id::unique(("approw", i)), expanded, 0.22);
                        if open > 0.01 {
                            ui.set_opacity(open);
                            ui.add_space(6.0);
                            let a = &mut self.apps[i];
                            let has_image = !a.image.trim().is_empty();
                            egui::Grid::new(("appgrid", i)).num_columns(2).spacing(egui::vec2(12.0, 8.0)).show(ui, |ui| {
                                ui.label(RichText::new(t("Obrazek")).font(bold(12.0)).color(muted_c()));
                                ui.horizontal(|ui| {
                                    if button(ui, g, t("Wybierz obrazek…"), None, egui::vec2(140.0, 30.0), Kind::Normal).clicked() {
                                        pick_image = Some(i);
                                    }
                                    if has_image && button(ui, g, t("Usuń obrazek"), None, egui::vec2(110.0, 30.0), Kind::Ghost).clicked() {
                                        clear_image = Some(i);
                                    }
                                    if !has_image {
                                        ui.label(RichText::new(t("teraz: ikonka programu")).size(12.0).color(faint_c()));
                                    }
                                });
                                ui.end_row();
                                ui.label(RichText::new(t("Kolor")).font(bold(12.0)).color(muted_c()));
                                if ui.color_edit_button_srgb(&mut a.color).changed() {
                                    changed = true;
                                }
                                ui.end_row();
                                for (label, val, hint) in [(t("Program"), &mut a.exe, t("np. discord.exe")), (t("Tytuł karty"), &mut a.title, t("np. Discord")), (t("Gdy zamknięta"), &mut a.open, t("adres strony albo discord://"))] {
                                    ui.label(RichText::new(label).font(bold(12.0)).color(muted_c()));
                                    if ui.add(egui::TextEdit::singleline(val).hint_text(hint).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 7.0))).changed() {
                                        changed = true;
                                    }
                                    ui.end_row();
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
                if let Some(i) = pick_image {
                    let file = rfd::FileDialog::new()
                        .set_title(t("Wybierz obrazek dla aplikacji — SnapCiach"))
                        .add_filter(t("Obrazy"), &["png", "jpg", "jpeg", "webp", "ico", "bmp", "gif"])
                        .pick_file();
                    if let Some(f) = file {
                        match icons::import_image(&f, &self.apps[i].name) {
                            Ok(path) => {
                                self.apps[i].image = path.display().to_string();
                                changed = true;
                                self.load_app_icons(&ctx);
                                sounds::play(Sound::Snip);
                                self.toast(t("Dodano obrazek"));
                            }
                            Err(e) => self.toast(e),
                        }
                    }
                }
                if let Some(i) = clear_image {
                    self.apps[i].image.clear();
                    changed = true;
                    self.load_app_icons(&ctx);
                }
                if let Some(i) = remove {
                    self.apps.remove(i);
                    self.expanded_app = None;
                    changed = true;
                }
                if let Some((x, y)) = swap {
                    self.apps.swap(x, y);
                    changed = true;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if button(ui, g, t("+  Dodaj aplikację"), None, egui::vec2(170.0, 36.0), Kind::Primary).clicked() {
                        self.apps.push(AppDraft { name: t("Nowa aplikacja").into(), exe: String::new(), title: String::new(), open: String::new(), color: [0xE1, 0x1D, 0x48], image: String::new() });
                        self.expanded_app = Some(self.apps.len() - 1);
                        changed = true;
                    }
                    if button(ui, g, t("Odśwież ikonki"), None, egui::vec2(130.0, 36.0), Kind::Normal).clicked() {
                        let apps: Vec<AppTarget> = self.apps.iter().map(AppDraft::to_target).collect();
                        let tx = self.tx.clone();
                        let c2 = ctx.clone();
                        std::thread::spawn(move || {
                            icons::refresh(&apps, true);
                            let _ = tx.send(Msg::IconsReady);
                            c2.request_repaint();
                        });
                    }
                    if button(ui, g, t("Przywróć domyślne"), None, egui::vec2(150.0, 36.0), Kind::Ghost).clicked() {
                        self.apps = config::default_targets().iter().map(AppDraft::from).collect();
                        changed = true;
                    }
                });
                if changed {
                    self.mark_dirty();
                }
            });
        });
    }

    // ── Widok: Ustawienia ───────────────────────────────────────────────────

    fn set_binding(&mut self, slot: Option<usize>) {
        if self.binding.is_some() != slot.is_some() {
            let cmd = if slot.is_some() { "hotkeys off" } else { "hotkeys on" };
            std::thread::spawn(move || {
                let _ = ipc::send(cmd, Duration::from_secs(2));
            });
        }
        self.binding = slot;
    }

    fn capture_binding(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.binding else { return };
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                if key == egui::Key::Escape {
                    self.set_binding(None);
                    return;
                }
                if let Some(tok) = key_token(key) {
                    let is_f = tok.starts_with('F') && tok.len() <= 3;
                    if !(modifiers.ctrl || modifiers.alt || modifiers.shift || is_f) {
                        self.toast(t("Dodaj Ctrl, Alt albo Shift"));
                        continue;
                    }
                    let mut parts = Vec::new();
                    if modifiers.ctrl {
                        parts.push("ctrl".to_string());
                    }
                    if modifiers.alt {
                        parts.push("alt".to_string());
                    }
                    if modifiers.shift {
                        parts.push("shift".to_string());
                    }
                    parts.push(tok);
                    while self.cfg.hotkeys.len() <= slot {
                        self.cfg.hotkeys.push(String::new());
                    }
                    self.cfg.hotkeys[slot] = parts.join("+");
                    self.set_binding(None);
                    sounds::play(Sound::Click);
                    self.save_now();
                    return;
                }
            }
        }
    }

    fn view_settings(&mut self, ui: &mut egui::Ui) {
        self.view_head(ui, t("Ustawienia"), t("Zmiany zapisują się same"), false);
        let g = &self.g.clone();
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let total = ui.available_width();
            let two = total > 900.0;
            let colw = if two { (total - 16.0) / 2.0 } else { total };
            let mut changed = false;
            let mut cols = |ui: &mut egui::Ui, idx: usize, this: &mut Self| {
                let a = this.appear(1 + idx);
                match idx {
                    0 => {
                        card(ui, g, t("Skróty klawiszowe"), a, |ui| {
                            ui.set_width(colw - 42.0);
                            while this.cfg.hotkeys.len() < 2 {
                                this.cfg.hotkeys.push(String::new());
                            }
                            for (slot, label) in [(0usize, t("Główny skrót")), (1, t("Zapasowy skrót"))] {
                                ui.label(RichText::new(label).font(bold(12.0)).color(muted_c()));
                                ui.horizontal(|ui| {
                                    let hk = this.cfg.hotkeys[slot].clone();
                                    if keycaps(ui, &hk, this.binding == Some(slot)).on_hover_text(t("Kliknij i wciśnij nowy skrót")).clicked() {
                                        let next = if this.binding == Some(slot) { None } else { Some(slot) };
                                        this.set_binding(next);
                                    }
                                    if button(ui, g, "PrtSc", None, egui::vec2(60.0, 30.0), Kind::Normal).clicked() {
                                        this.cfg.hotkeys[slot] = "PrintScreen".into();
                                        this.set_binding(None);
                                        this.save_now();
                                    }
                                    if button(ui, g, t("Wyczyść"), None, egui::vec2(72.0, 30.0), Kind::Ghost).clicked() {
                                        this.cfg.hotkeys[slot].clear();
                                        this.set_binding(None);
                                        this.save_now();
                                    }
                                });
                                ui.add_space(4.0);
                            }
                            if ui.link(RichText::new(t("PrtSc nie działa? Wyłącz go w ustawieniach Windows")).size(12.5)).clicked() {
                                crate::platform::open_uri("ms-settings:easeofaccess-keyboard");
                            }
                        });
                    }
                    1 => {
                        card(ui, g, t("Zapis i schowek"), a, |ui| {
                            ui.set_width(colw - 42.0);
                            row(ui, t("Kopiuj od razu"), t("po zaznaczeniu i po każdym rysunku"), |ui| changed |= switch(ui, g, &mut this.cfg.auto_copy));
                            row(ui, t("Zapisuj automatycznie"), t("każdy wycinek trafia do folderu"), |ui| changed |= switch(ui, g, &mut this.cfg.auto_save));
                            ui.label(RichText::new(t("Folder na wycinki")).font(bold(12.0)).color(muted_c()));
                            ui.horizontal(|ui| {
                                let default = this.cfg.save_dir();
                                if ui.add(egui::TextEdit::singleline(&mut this.cfg.save_dir).hint_text(default.display().to_string()).desired_width(ui.available_width() - 100.0).margin(egui::vec2(12.0, 9.0))).changed() {
                                    changed = true;
                                }
                                if button(ui, g, t("Wybierz…"), None, egui::vec2(90.0, 36.0), Kind::Normal).clicked() {
                                    if let Some(p) = rfd::FileDialog::new().set_directory(&default).pick_folder() {
                                        this.cfg.save_dir = p.display().to_string();
                                        changed = true;
                                    }
                                }
                            });
                        });
                    }
                    2 => {
                        card(ui, g, t("Wygląd i dźwięki"), a, |ui| {
                            ui.set_width(colw - 42.0);
                            row(ui, t("Dźwięki"), t("najechanie, kliknięcie, „ciach”"), |ui| {
                                if switch(ui, g, &mut this.cfg.sounds) {
                                    sounds::set_enabled(this.cfg.sounds);
                                    if this.cfg.sounds {
                                        sounds::play(Sound::Snip);
                                    }
                                    changed = true;
                                }
                            });
                            row(ui, t("Ekran powitalny"), t("logo Flint Studio raz po włączeniu komputera"), |ui| changed |= switch(ui, g, &mut this.cfg.splash));
                            ui.label(RichText::new(t("Motyw")).font(bold(12.0)).color(muted_c()));
                            ui.add_space(2.0);
                            if let Some(key) = theme_tiles(ui, g, &this.cfg.theme) {
                                this.cfg.theme = key.to_string();
                                theme::set_theme(key);
                                apply_style(&ctx);
                                this.g.grad = make_grad(&ctx);
                                this.toast(tf("Motyw: {}", &[&t(theme::current().name)]));
                                changed = true;
                            }
                            ui.label(RichText::new(t("Te same motywy co w Ferrnote — zmieniają też nakładkę do wycinania.")).size(12.0).color(faint_c()));
                        });
                    }
                    _ => {
                        card(ui, g, t("Ogólne"), a, |ui| {
                            ui.set_width(colw - 42.0);
                            row(ui, t("Język"), t("polski albo angielski"), |ui| {
                                for (key, name) in [("en", "English"), ("pl", "Polski")] {
                                    let on = this.cfg.lang == key;
                                    if chip(ui, g, name, None, on).clicked() && !on {
                                        sounds::play(Sound::Click);
                                        this.cfg.lang = key.to_string();
                                        crate::i18n::set_lang(key);
                                        changed = true;
                                    }
                                }
                            });
                            let mut auto = this.autostart;
                            row(ui, t("Uruchamiaj z Windows"), t("tylko program w tle, bez okna"), |ui| {
                                if switch(ui, g, &mut auto) {
                                    match winutil::set_autostart(auto) {
                                        Ok(()) => this.autostart = auto,
                                        Err(e) => this.toast(tf("Nie udało się: {}", &[&e])),
                                    }
                                }
                            });
                            row(ui, t("Ciche aktualizacje"), t("pobiera nowe wersje w tle"), |ui| changed |= switch(ui, g, &mut this.cfg.auto_update));
                            ui.horizontal(|ui| {
                                if button(ui, g, t("Wyczyść historię"), None, egui::vec2(150.0, 34.0), Kind::Normal).clicked() {
                                    let _ = std::fs::remove_dir_all(config::history_dir());
                                    this.history.clear();
                                    this.toast(t("Historia wyczyszczona"));
                                }
                                if button(ui, g, t("Zamknij całkowicie"), None, egui::vec2(160.0, 34.0), Kind::Danger).on_hover_text(t("Wyłącza też skróty i ikonę przy zegarze")).clicked() {
                                    let _ = ipc::send("quit", Duration::from_secs(2));
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                }
            };
            if two {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(colw);
                        cols(ui, 0, self);
                        ui.add_space(16.0);
                        cols(ui, 2, self);
                    });
                    ui.add_space(16.0 - 8.0);
                    ui.vertical(|ui| {
                        ui.set_width(colw);
                        cols(ui, 1, self);
                        ui.add_space(16.0);
                        cols(ui, 3, self);
                    });
                });
            } else {
                for i in 0..4 {
                    cols(ui, i, self);
                    ui.add_space(16.0);
                }
            }
            if changed {
                self.mark_dirty();
            }
        });
    }

    fn handle_msgs(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::SnipDone(r) => {
                    self.snipping = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    self.last_scan = None;
                    if let Some(e) = r.strip_prefix("err ") {
                        self.toast(tf("Nie udało się wyciąć: {}", &[&e]));
                    } else if r == "busy" {
                        self.toast(t("Wycinanie już trwa"));
                    }
                }
                Msg::Toast(s) => self.toast(s),
                Msg::Thumb(p, img) => {
                    if let Some(h) = self.history.iter_mut().find(|h| h.path == p) {
                        h.tex = Some(ctx.load_texture(p.display().to_string(), img, egui::TextureOptions::LINEAR));
                        h.loading = false;
                    }
                }
                Msg::Agent(ok) => self.agent_ok = Some(ok),
                Msg::IconsReady => self.load_app_icons(ctx),
                Msg::UpdChecked(r) => {
                    self.upd = match r {
                        Ok(Some(a)) => {
                            sounds::play(Sound::Click);
                            Upd::Available(a)
                        }
                        Ok(None) => Upd::Latest,
                        Err(e) => Upd::Error(e),
                    }
                }
                Msg::UpdInstalled(r) => {
                    self.upd = match r {
                        Ok(Some(v)) => {
                            sounds::play(Sound::Snip);
                            Upd::Done(v)
                        }
                        Ok(None) => Upd::Latest,
                        Err(e) => Upd::Error(e),
                    }
                }
                Msg::AgentVersion(v) => self.agent_version = Some(v),
            }
        }
        if self.dirty_at.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
            self.save_now();
        }
    }

    /// Ekran powitalny Flint Studio: znak wskakuje ze skrą, napis, potem znika.
    /// Klik albo klawisz pomija.
    fn splash_layer(&mut self, ctx: &egui::Context) {
        let Some(mut start) = self.splash else { return };
        // Odliczanie od chwili, gdy okno naprawdę się pokazało.
        if ctx.cumulative_pass_nr() < 4 {
            start = Instant::now();
            self.splash = Some(start);
        }
        let skip = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        let mut age = start.elapsed().as_secs_f32();
        if skip && age < SPLASH_LEN - 0.35 {
            // Przeskocz od razu do znikania.
            start -= Duration::from_secs_f32(SPLASH_LEN - 0.35 - age);
            self.splash = Some(start);
            age = SPLASH_LEN - 0.35;
        }
        if age >= SPLASH_LEN {
            self.splash = None;
            // Zapis na końcu: agent uruchomiony przez okno zdąży już założyć sesję.
            mark_splash_seen();
            return;
        }
        ctx.request_repaint();
        let r = ctx.content_rect();
        // Całość znika w ostatnich 0.35 s.
        let out = ((SPLASH_LEN - age) / 0.35).clamp(0.0, 1.0);
        let out = out * out * (3.0 - 2.0 * out);
        let area = egui::Area::new(Id::unique("flint-splash")).order(egui::Order::Foreground).fixed_pos(r.min).interactable(true);
        let mut clicked = false;
        area.show(ctx, |ui| {
            let resp = ui.allocate_rect(r, Sense::click());
            clicked = resp.clicked();
            let p = ui.painter();
            // Tło okna + łuna w kolorach Flint Studio.
            p.rect_filled(r, 0.0, alpha(bg_c(), out));
            let center = r.center() - egui::vec2(0.0, 34.0);
            let k = ((age - 0.05) / 0.7).clamp(0.0, 1.0);
            let pop = spring(k);
            let violet = Color32::from_rgb(0x7c, 0x3a, 0xed);
            let crimson = Color32::from_rgb(0xe1, 0x1d, 0x48);
            let orb = |c: egui::Pos2, size: f32, col: Color32, a: f32| {
                p.image(self.g.orb.id(), Rect::from_center_size(c, Vec2::splat(size)), UV, alpha(col, a * out));
            };
            orb(center + egui::vec2(-150.0, -40.0), 620.0 * (0.7 + 0.3 * ease(k)), violet, 0.55);
            orb(center + egui::vec2(170.0, 80.0), 560.0 * (0.7 + 0.3 * ease(k)), crimson, 0.42);
            orb(center, 300.0 * pop.max(0.0), Color32::from_rgb(0xff, 0x6a, 0xb0), 0.35);

            // Znak Flint Studio.
            let size = 220.0 * (0.55 + 0.45 * pop);
            let rect = Rect::from_center_size(center, Vec2::splat(size));
            p.image(self.flint_mark.id(), rect, UV, alpha(Color32::WHITE, ease(k * 1.6) * out));

            // Iskra: błysk w punkcie skry (330,148 z 512) + odlatujące iskierki.
            let spark = rect.min + egui::vec2(330.0, 148.0) / 512.0 * size;
            let fl = ((age - 0.45) / 0.5).clamp(0.0, 1.0);
            if fl > 0.0 && fl < 1.0 {
                let a = (1.0 - fl) * out;
                let flash = 1.0 - (fl * 2.0 - 1.0).abs();
                p.image(self.g.orb.id(), Rect::from_center_size(spark, Vec2::splat(120.0 * flash + 20.0)), UV, alpha(Color32::WHITE, 0.8 * flash * out));
                for i in 0..9 {
                    let ang = -0.2 - i as f32 * 0.42 + (i as f32 * 1.7).sin() * 0.15;
                    let dir = egui::vec2(ang.cos(), ang.sin());
                    let dist = 18.0 + ease(fl) * (60.0 + 14.0 * (i % 3) as f32);
                    let a0 = spark + dir * dist;
                    let a1 = spark + dir * (dist - 10.0 - 6.0 * (1.0 - fl));
                    let col = if i % 2 == 0 { Color32::from_rgb(0xff, 0xd6, 0xec) } else { Color32::from_rgb(0xff, 0x9a, 0xc8) };
                    p.line_segment([a1, a0], Stroke::new(2.0, alpha(col, a)));
                }
            }

            // Napisy.
            let tk = ((age - 0.35) / 0.55).clamp(0.0, 1.0);
            let ta = ease(tk) * out;
            let y = rect.bottom() + 26.0 + (1.0 - ease(tk)) * 14.0;
            p.text(egui::pos2(center.x, y), egui::Align2::CENTER_TOP, "Flint Studio", display(30.0), alpha(Color32::WHITE, ta));
            let sk = ((age - 0.7) / 0.5).clamp(0.0, 1.0);
            let sub = if crate::i18n::is_en() { "presents  ·  SnapCiach" } else { "przedstawia  ·  SnapCiach" };
            p.text(egui::pos2(center.x, y + 46.0), egui::Align2::CENTER_TOP, sub, bold(14.0), alpha(muted_c(), ease(sk) * out));
        });
        if clicked && age < SPLASH_LEN - 0.35 {
            self.splash = Some(start - Duration::from_secs_f32(SPLASH_LEN - 0.35 - age));
        }
    }

    /// Powiadomienie u dołu (pigułka z gradientem, wjeżdża od dołu).
    fn toast_layer(&self, ctx: &egui::Context) {
        let Some((msg, t)) = &self.toast else { return };
        let age = t.elapsed().as_secs_f32();
        if age > 3.2 {
            return;
        }
        let a = spring((age / 0.5).min(1.0)).min(1.0).min(((3.2 - age) / 0.4).clamp(0.0, 1.0));
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("toast")));
        let g = p.layout_no_wrap(msg.clone(), bold(13.5), Color32::WHITE);
        let r = ctx.content_rect();
        let size = g.size() + egui::vec2(36.0, 18.0);
        let rect = Rect::from_center_size(egui::pos2(r.center().x + 118.0, r.bottom() - 40.0 + (1.0 - a) * 30.0), size);
        glow(&p, rect, size.y / 2.0, c(theme::accent_light()), 1.2 * a);
        grad_fill(&p, &self.g, rect, size.y / 2.0, alpha(Color32::WHITE, a));
        p.galley(rect.center() - g.size() / 2.0, g, alpha(Color32::WHITE, a));
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

impl eframe::App for WinApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_msgs(ctx);
        self.scan_history(ctx);
        self.capture_binding(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let b = theme::window_bg();
        [b.0 as f32 / 255.0, b.1 as f32 / 255.0, b.2 as f32 / 255.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.backdrop(&ctx);
        // Rogi i obwódka okna (Windows 11) — po pierwszych klatkach, gdy okno już istnieje.
        if self.styled_for.as_deref() != Some(theme::current().key) && ctx.cumulative_pass_nr() > 2 {
            let l = theme::current().line;
            let border = theme::mix(theme::window_bg(), l, 0.22);
            if winutil::style_own_window(WINDOW_TITLE, border) {
                self.styled_for = Some(theme::current().key.to_string());
            }
        }
        egui::Panel::top("pasek-tytulu")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show(ui, |ui| self.titlebar(ui));
        egui::Panel::left("menu")
            .resizable(false)
            .exact_size(236.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 4, bottom: 16 }))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: 22, right: 30, top: 0, bottom: 22 })).show(ui, |ui| {
            // Przejście widoku: wjazd od dołu + pojawianie się.
            let a = ease(self.view_at.elapsed().as_secs_f32() / 0.5);
            if a < 1.0 {
                ctx.request_repaint();
            }
            match self.view {
                View::Snips => self.view_snips(ui),
                View::Send => self.view_send(ui),
                View::Settings => self.view_settings(ui),
            }
        });
        self.toast_layer(&ctx);
        self.splash_layer(&ctx);
        self.resize_edges(&ctx);
        // Tło delikatnie „płynie” (jak w Fernnote) — wolne odświeżanie, gdy okno jest aktywne.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        ctx.request_repaint_after(Duration::from_millis(if focused { 60 } else { 500 }));
    }
}

/// Uruchamia okno (albo przywraca już otwarte).
pub fn run(restart: bool) {
    let Some(_instance) = update::SingleInstance::acquire("SnapCiach-okno", restart) else {
        winutil::focus_window(WINDOW_TITLE);
        return;
    };
    let icon = egui::IconData { rgba: crate::platform::app_icon_rgba(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([1240.0, 760.0])
            .with_min_inner_size([1000.0, 600.0])
            .with_icon(icon)
            // Własny pasek tytułu w stylu Ferrnote zamiast systemowego.
            .with_decorations(false)
            .with_resizable(true),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(WINDOW_TITLE, options, Box::new(|cc| Ok(Box::new(WinApp::new(cc))))) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("SnapCiach")
            .set_description(tf("Nie udało się otworzyć okna: {}\n\nSkróty dalej działają w tle.", &[&e]))
            .show();
    }
}

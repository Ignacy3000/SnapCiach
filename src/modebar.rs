//! Tryby wycinania i pasek u góry ekranu (jak w Narzędziu Wycinanie).

use crate::i18n::t;
use crate::gfx::rounded_rect_path;
use crate::theme::*;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnipMode {
    Rect,
    Window,
    Screen,
    Free,
}

impl SnipMode {
    pub const ALL: [SnipMode; 4] = [SnipMode::Rect, SnipMode::Window, SnipMode::Screen, SnipMode::Free];

    pub fn key(self) -> &'static str {
        match self {
            SnipMode::Rect => "rect",
            SnipMode::Window => "window",
            SnipMode::Screen => "screen",
            SnipMode::Free => "free",
        }
    }

    pub fn from_key(s: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.key() == s.trim()).unwrap_or(SnipMode::Rect)
    }

    pub fn label(self) -> &'static str {
        match self {
            SnipMode::Rect => t("Prostokąt"),
            SnipMode::Window => t("Okno"),
            SnipMode::Screen => t("Cały ekran"),
            SnipMode::Free => t("Odręczny"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SnipMode::Rect => t("Przeciągnij, aby zaznaczyć obszar  ·  Esc = anuluj"),
            SnipMode::Window => t("Kliknij okno  ·  Esc = anuluj"),
            SnipMode::Screen => t("Kliknij monitor  ·  Esc = anuluj"),
            SnipMode::Free => t("Obrysuj kształt myszką  ·  Esc = anuluj"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarBtn {
    Mode(SnipMode),
    Close,
}

pub struct ModeBar {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub margin: i32,
    items: Vec<(BarBtn, f32, f32)>, // (przycisk, x, szerokość)
    bs: f32,
    s: f32,
}

impl ModeBar {
    /// Pasek na środku u góry monitora.
    pub fn layout(mon: (i32, i32, i32, i32), s: f32) -> Self {
        let bs = 40.0 * s;
        let mw = 118.0 * s; // ikonka + podpis
        let gap = 4.0 * s;
        let pad = 6.0 * s;
        let sep = 12.0 * s;
        let mut items = Vec::new();
        let mut x = pad;
        for m in SnipMode::ALL {
            items.push((BarBtn::Mode(m), x, mw));
            x += mw + gap;
        }
        x += sep - gap;
        items.push((BarBtn::Close, x, bs));
        x += bs;
        let w = (x + pad).ceil() as i32;
        let h = (bs + 2.0 * pad).ceil() as i32;
        let (mx, my, mw, _) = mon;
        Self { x: mx + (mw - w) / 2, y: my + (18.0 * s) as i32, w, h, margin: (12.0 * s) as i32, items, bs, s }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && px <= (self.x + self.w) as f32 && py >= self.y as f32 && py <= (self.y + self.h) as f32
    }

    pub fn hit(&self, px: f32, py: f32) -> Option<BarBtn> {
        if !self.contains(px, py) {
            return None;
        }
        let lx = px - self.x as f32;
        self.items.iter().find(|(_, bx, bw)| lx >= *bx && lx <= bx + bw).map(|(b, _, _)| *b)
    }

    /// Podpisy trybów: (tekst, x, linia bazowa, aktywny) w pikselach ekranu.
    pub fn labels(&self, current: SnipMode) -> Vec<(&'static str, f32, f32, bool)> {
        let s = self.s;
        self.items
            .iter()
            .filter_map(|(b, bx, _)| match b {
                BarBtn::Mode(m) => Some((m.label(), self.x as f32 + bx + 40.0 * s, self.y as f32 + self.h as f32 / 2.0 + 5.0 * s, *m == current)),
                BarBtn::Close => None,
            })
            .collect()
    }

    pub fn render(&self, current: SnipMode, hover: Option<BarBtn>) -> Option<Pixmap> {
        let s = self.s;
        let m = self.margin as f32;
        let (w, h) = (self.w as f32, self.h as f32);
        let mut pm = Pixmap::new((self.w + 2 * self.margin) as u32, (self.h + 2 * self.margin) as u32)?;
        let t = Transform::identity();
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for i in (1..=6).rev() {
            let e = i as f32 * 1.6 * s;
            if let Some(p) = rounded_rect_path(m - e, m - e + 3.0 * s, w + 2.0 * e, h + 2.0 * e, 12.0 * s + e) {
                paint.set_color_rgba8(0, 0, 0, 14);
                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            }
        }
        if let Some(p) = rounded_rect_path(m, m, w, h, 12.0 * s) {
            paint.set_color_rgba8(ov_bg().0, ov_bg().1, ov_bg().2, 248);
            pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            paint.set_color_rgba8(ov_border().0, ov_border().1, ov_border().2, 255);
            pm.stroke_path(&p, &paint, &Stroke { width: 1.0 * s, ..Default::default() }, t, None);
        }
        let pad = 6.0 * s;
        for &(btn, bx, bw) in &self.items {
            let (x0, y0) = (m + bx, m + pad);
            let active = btn == BarBtn::Mode(current);
            let bg = match (active, hover == Some(btn)) {
                (true, true) => Some(accent_light()),
                (true, false) => Some(accent()),
                (false, true) => Some(ov_hover()),
                _ => None,
            };
            if let Some(c) = bg {
                if let Some(p) = rounded_rect_path(x0, y0, bw, self.bs, 9.0 * s) {
                    paint.set_color_rgba8(c.0, c.1, c.2, 255);
                    pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                }
            }
            let (cx, cy) = (x0 + 20.0 * s, y0 + self.bs / 2.0);
            match btn {
                BarBtn::Mode(md) => mode_icon(&mut pm, md, cx, cy, s),
                BarBtn::Close => {
                    stroke(&mut pm, &[(-6.0, -6.0), (6.0, 6.0)], cx, cy, s, false);
                    stroke(&mut pm, &[(6.0, -6.0), (-6.0, 6.0)], cx, cy, s, false);
                }
            }
        }
        // Separator przed X.
        if let Some(&(_, bx, _)) = self.items.last() {
            if let Some(r) = Rect::from_xywh(m + bx - 7.0 * s, m + 12.0 * s, 1.0 * s, h - 24.0 * s) {
                paint.set_color_rgba8(ov_border().0, ov_border().1, ov_border().2, 255);
                pm.fill_rect(r, &paint, t, None);
            }
        }
        Some(pm)
    }
}

fn stroke(pm: &mut Pixmap, pts: &[(f32, f32)], cx: f32, cy: f32, s: f32, close: bool) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx + pts[0].0 * s, cy + pts[0].1 * s);
    for p in &pts[1..] {
        pb.line_to(cx + p.0 * s, cy + p.1 * s);
    }
    if close {
        pb.close();
    }
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(ov_icon().0, ov_icon().1, ov_icon().2, 255);
        let st = Stroke { width: 2.0 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
    }
}

/// Ikona trybu (rysowana też w oknie aplikacji).
pub fn mode_icon(pm: &mut Pixmap, m: SnipMode, cx: f32, cy: f32, s: f32) {
    match m {
        SnipMode::Rect => {
            // Prostokąt z narożnikami zaznaczenia.
            for (a, b, c) in [
                ((-9.0, -3.0), (-9.0, -7.0), (-5.0, -7.0)),
                ((5.0, -7.0), (9.0, -7.0), (9.0, -3.0)),
                ((9.0, 3.0), (9.0, 7.0), (5.0, 7.0)),
                ((-5.0, 7.0), (-9.0, 7.0), (-9.0, 3.0)),
            ] {
                stroke(pm, &[a, b, c], cx, cy, s, false);
            }
        }
        SnipMode::Window => {
            stroke(pm, &[(-9.0, -7.0), (9.0, -7.0), (9.0, 7.0), (-9.0, 7.0)], cx, cy, s, true);
            stroke(pm, &[(-9.0, -3.0), (9.0, -3.0)], cx, cy, s, false);
        }
        SnipMode::Screen => {
            stroke(pm, &[(-10.0, -7.0), (10.0, -7.0), (10.0, 5.0), (-10.0, 5.0)], cx, cy, s, true);
            stroke(pm, &[(-4.0, 9.0), (4.0, 9.0)], cx, cy, s, false);
        }
        SnipMode::Free => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 8.0 * s, cy + 2.0 * s);
            pb.cubic_to(cx - 10.0 * s, cy - 8.0 * s, cx + 2.0 * s, cy - 10.0 * s, cx + 7.0 * s, cy - 4.0 * s);
            pb.cubic_to(cx + 12.0 * s, cy + 2.0 * s, cx + 2.0 * s, cy + 9.0 * s, cx - 3.0 * s, cy + 7.0 * s);
            if let Some(p) = pb.finish() {
                let mut paint = Paint::default();
                paint.anti_alias = true;
                paint.set_color_rgba8(ov_icon().0, ov_icon().1, ov_icon().2, 255);
                let st = Stroke { width: 2.0 * s, line_cap: LineCap::Round, ..Default::default() };
                pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
            }
        }
    }
}

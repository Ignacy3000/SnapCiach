//! Panel akcji obok zaznaczenia: Kopiuj, Zapisz, Zapisz jako, Wyślij do…

use crate::i18n::t;
use crate::config::AppTarget;
use crate::gfx::rounded_rect_path;
use crate::theme::*;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelBtn {
    Copy,
    Save,
    SaveAs,
    Send(usize),
}

enum Row {
    Header(&'static str),
    Hint(&'static str),
    Button { btn: PanelBtn, label: String, keys: &'static str, dot: Option<Rgb> },
}

/// Podpis do narysowania na ekranie (tekst rysuje main.rs, bo tam jest czcionka).
pub struct Label {
    pub text: String,
    pub x: f32,
    /// Jeśli Some — tekst wyrównany do prawej do tej współrzędnej.
    pub right: Option<f32>,
    pub baseline: f32,
    pub px: f32,
    pub color: Rgb,
    pub alpha: u32,
}

pub struct Panel {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub margin: i32,
    /// true = panel po prawej stronie zaznaczenia (wjeżdża z lewej).
    pub right_side: bool,
    rows: Vec<(Row, f32, f32)>, // (wiersz, y względem panelu, wysokość)
    s: f32,
}

impl Panel {
    pub fn layout(sel: (i32, i32, i32, i32), mon: (i32, i32, i32, i32), s: f32, apps: &[AppTarget]) -> Self {
        let mut rows = Vec::new();
        rows.push(Row::Header(t("Wycinek")));
        rows.push(Row::Button { btn: PanelBtn::Copy, label: t("Kopiuj").into(), keys: "Ctrl+C", dot: None });
        rows.push(Row::Button { btn: PanelBtn::Save, label: t("Zapisz").into(), keys: "Ctrl+S", dot: None });
        rows.push(Row::Button { btn: PanelBtn::SaveAs, label: t("Zapisz jako…").into(), keys: "Ctrl+Shift+S", dot: None });
        if !apps.is_empty() {
            rows.push(Row::Header(t("Wyślij do")));
            rows.push(Row::Hint(t("wkleja — Enter naciskasz Ty")));
            for (i, a) in apps.iter().enumerate() {
                let dot = Some((a.color[0], a.color[1], a.color[2]));
                rows.push(Row::Button { btn: PanelBtn::Send(i), label: a.name.clone(), keys: "", dot });
            }
        }

        let pad = 8.0 * s;
        let mut y = pad;
        let mut placed = Vec::new();
        for r in rows {
            let h = match r {
                Row::Header(_) => 26.0 * s,
                Row::Hint(_) => 18.0 * s,
                Row::Button { .. } => 34.0 * s,
            };
            placed.push((r, y, h));
            y += h;
        }
        let w = (240.0 * s) as i32;
        let h = (y + pad) as i32;

        let (sx, sy, sw, _sh) = sel;
        let (mx, my, mw, mh) = mon;
        let gap = (14.0 * s) as i32;
        let (mut x, right_side) = if sx + sw + gap + w <= mx + mw {
            (sx + sw + gap, true)
        } else if sx - gap - w >= mx {
            (sx - gap - w, false)
        } else {
            (sx + sw - gap - w, false)
        };
        x = x.clamp(mx, (mx + mw - w).max(mx));
        let inside = !right_side && x > sx && x < sx + sw;
        let mut py = if inside { sy + gap } else { sy };
        py = py.clamp(my, (my + mh - h).max(my));
        Self { x, y: py, w, h, margin: (12.0 * s) as i32, right_side, rows: placed, s }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && px <= (self.x + self.w) as f32 && py >= self.y as f32 && py <= (self.y + self.h) as f32
    }

    pub fn hit(&self, px: f32, py: f32) -> Option<PanelBtn> {
        if !self.contains(px, py) {
            return None;
        }
        let ly = py - self.y as f32;
        self.rows.iter().find_map(|(r, y, h)| match r {
            Row::Button { btn, .. } if ly >= *y && ly < y + h => Some(*btn),
            _ => None,
        })
    }

    pub fn render(&self, hover: Option<PanelBtn>, icons: &[Option<Pixmap>]) -> Option<Pixmap> {
        let s = self.s;
        let m = self.margin as f32;
        let (w, h) = (self.w as f32, self.h as f32);
        let mut pm = Pixmap::new((self.w + 2 * self.margin) as u32, (self.h + 2 * self.margin) as u32)?;
        let t = Transform::identity();
        let mut paint = Paint::default();
        paint.anti_alias = true;

        for i in (1..=6).rev() {
            let e = i as f32 * 1.6 * s;
            if let Some(p) = rounded_rect_path(m - e, m - e + 3.0 * s, w + 2.0 * e, h + 2.0 * e, 14.0 * s + e) {
                paint.set_color_rgba8(0, 0, 0, 14);
                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            }
        }
        if let Some(p) = rounded_rect_path(m, m, w, h, 14.0 * s) {
            if let Some(shader) = tiny_skia::LinearGradient::new(
                tiny_skia::Point::from_xy(m, m),
                tiny_skia::Point::from_xy(m + w, m + h),
                vec![
                    tiny_skia::GradientStop::new(0.0, tiny_skia::Color::from_rgba8(ov_hover().0, ov_hover().1, ov_hover().2, 250)),
                    tiny_skia::GradientStop::new(1.0, tiny_skia::Color::from_rgba8(ov_bg().0, ov_bg().1, ov_bg().2, 250)),
                ],
                tiny_skia::SpreadMode::Pad,
                t,
            ) {
                let mut gp = Paint { shader, anti_alias: true, ..Default::default() };
                pm.fill_path(&p, &gp, FillRule::Winding, t, None);
                gp.set_color_rgba8(ov_border().0, ov_border().1, ov_border().2, 255);
                pm.stroke_path(&p, &gp, &Stroke { width: 1.0 * s, ..Default::default() }, t, None);
            }
        }

        let pad = 8.0 * s;
        for (row, y, rh) in &self.rows {
            let y = m + y;
            match row {
                Row::Header(_) if y > m + pad + 1.0 => {
                    if let Some(r) = Rect::from_xywh(m + pad, y + 2.0 * s, w - 2.0 * pad, 1.0 * s) {
                        paint.set_color_rgba8(ov_border().0, ov_border().1, ov_border().2, 255);
                        pm.fill_rect(r, &paint, t, None);
                    }
                }
                Row::Button { btn, dot, .. } => {
                    let hovered = hover == Some(*btn);
                    let primary = *btn == PanelBtn::Copy;
                    if hovered || primary {
                        let c = match (hovered, primary) {
                            (true, true) => accent_light(),
                            (false, true) => accent(),
                            _ => ov_hover(),
                        };
                        if let Some(p) = rounded_rect_path(m + pad - 2.0 * s, y + 2.0 * s, w - 2.0 * pad + 4.0 * s, rh - 4.0 * s, 8.0 * s) {
                            paint.set_color_rgba8(c.0, c.1, c.2, 255);
                            pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                        }
                    }
                    let (cx, cy) = (m + pad + 14.0 * s, y + rh / 2.0);
                    match (btn, dot) {
                        (PanelBtn::Send(i), Some(c)) => {
                            let isz = 22.0 * s;
                            if let Some(Some(icon)) = icons.get(*i) {
                                let k = isz / icon.width() as f32;
                                let tr = Transform::from_row(k, 0.0, 0.0, k, cx - isz / 2.0, cy - isz / 2.0);
                                let pp = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
                                pm.draw_pixmap(0, 0, icon.as_ref(), &pp, tr, None);
                            } else if let Some(p) = PathBuilder::from_circle(cx, cy, isz / 2.0) {
                                paint.set_color_rgba8(c.0, c.1, c.2, 255);
                                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                            }
                        }
                        (PanelBtn::Copy, _) => icon_copy(&mut pm, cx, cy, s),
                        (PanelBtn::Save, _) => icon_save(&mut pm, cx, cy, s),
                        (PanelBtn::SaveAs, _) => icon_folder(&mut pm, cx, cy, s),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Some(pm)
    }

    /// Podpisy w pikselach ekranu (bez przesunięcia animacji).
    pub fn labels(&self, hover: Option<PanelBtn>, icons: &[Option<Pixmap>]) -> Vec<Label> {
        let s = self.s;
        let pad = 8.0 * s;
        let (x0, y0) = (self.x as f32, self.y as f32);
        let mut out = Vec::new();
        for (row, y, rh) in &self.rows {
            let y = y0 + y;
            match row {
                Row::Header(text) => out.push(Label {
                    text: text.to_uppercase(),
                    x: x0 + pad + 4.0 * s,
                    right: None,
                    baseline: y + rh - 7.0 * s,
                    px: 11.0 * s,
                    color: (0xB8, 0x9C, 0xD0),
                    alpha: 255,
                }),
                Row::Hint(text) => out.push(Label {
                    text: text.to_string(),
                    x: x0 + pad + 4.0 * s,
                    right: None,
                    baseline: y + rh - 6.0 * s,
                    px: 11.5 * s,
                    color: (0x9A, 0x86, 0xAE),
                    alpha: 255,
                }),
                Row::Button { btn, label, keys, .. } => {
                    let base = y + rh / 2.0 + 5.0 * s;
                    // Litera na kółku, gdy aplikacja nie ma ikonki.
                    if let PanelBtn::Send(i) = btn {
                        if !matches!(icons.get(*i), Some(Some(_))) {
                            let letter: String = label.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                            out.push(Label {
                                text: letter,
                                x: x0 + pad + 14.0 * s - 4.5 * s,
                                right: None,
                                baseline: y + rh / 2.0 + 4.5 * s,
                                px: 13.0 * s,
                                color: (0xFF, 0xFF, 0xFF),
                                alpha: 255,
                            });
                        }
                    }
                    out.push(Label { text: label.clone(), x: x0 + pad + 32.0 * s, right: None, baseline: base, px: 14.0 * s, color: ov_icon(), alpha: 255 });
                    if !keys.is_empty() {
                        let a = if hover == Some(*btn) || *btn == PanelBtn::Copy { 220 } else { 140 };
                        out.push(Label {
                            text: keys.to_string(),
                            x: 0.0,
                            right: Some(x0 + self.w as f32 - pad - 6.0 * s),
                            baseline: base,
                            px: 11.5 * s,
                            color: ov_icon(),
                            alpha: a,
                        });
                    }
                }
            }
        }
        out
    }
}

fn sp(pm: &mut Pixmap, path: Option<tiny_skia::Path>, s: f32) {
    if let Some(p) = path {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(ov_icon().0, ov_icon().1, ov_icon().2, 255);
        let st = Stroke { width: 1.8 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
    }
}

fn icon_copy(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    sp(pm, rounded_rect_path(cx - 3.0 * s, cy - 6.0 * s, 10.0 * s, 11.0 * s, 2.0 * s), s);
    sp(pm, rounded_rect_path(cx - 7.0 * s, cy - 2.0 * s, 10.0 * s, 11.0 * s, 2.0 * s), s);
}

fn icon_save(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - 7.0 * s);
    pb.line_to(cx, cy + 3.0 * s);
    pb.move_to(cx - 4.0 * s, cy - 1.0 * s);
    pb.line_to(cx, cy + 3.0 * s);
    pb.line_to(cx + 4.0 * s, cy - 1.0 * s);
    pb.move_to(cx - 7.0 * s, cy + 3.0 * s);
    pb.line_to(cx - 7.0 * s, cy + 7.0 * s);
    pb.line_to(cx + 7.0 * s, cy + 7.0 * s);
    pb.line_to(cx + 7.0 * s, cy + 3.0 * s);
    sp(pm, pb.finish(), s);
}

fn icon_folder(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 7.5 * s, cy + 6.0 * s);
    pb.line_to(cx - 7.5 * s, cy - 6.0 * s);
    pb.line_to(cx - 2.5 * s, cy - 6.0 * s);
    pb.line_to(cx - 0.5 * s, cy - 3.5 * s);
    pb.line_to(cx + 7.5 * s, cy - 3.5 * s);
    pb.line_to(cx + 7.5 * s, cy + 6.0 * s);
    pb.close();
    sp(pm, pb.finish(), s);
}

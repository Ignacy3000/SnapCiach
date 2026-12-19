//! Pasek narzędzi pojawiający się przy zaznaczeniu.

use crate::gfx::rounded_rect_path;
use crate::shapes::{draw_arrow, Tool};
use crate::theme::*;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Tool(Tool),
    Color(usize),
    Undo,
    Done,
    Close,
}

pub struct Toolbar {
    /// Pozycja i rozmiar samego paska (bez cienia) w pikselach ekranu.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Przyciski: (przycisk, x względem paska, szerokość).
    items: Vec<(Btn, f32, f32)>,
    seps: Vec<f32>,
    s: f32,
    /// Margines na cień wokół paska w pixmapie.
    pub margin: i32,
    /// true = pasek nad zaznaczeniem (wjeżdża z góry).
    pub above: bool,
}

impl Toolbar {
    /// Układa pasek przy zaznaczeniu (pod, nad albo w środku — gdzie się zmieści).
    pub fn layout(sel: (i32, i32, i32, i32), screen: (i32, i32, i32, i32), s: f32) -> Self {
        let bs = 34.0 * s;
        let gap = 3.0 * s;
        let pad = 6.0 * s;
        let sep = 12.0 * s;

        let mut items = Vec::new();
        let mut seps = Vec::new();
        let mut x = pad;
        for t in Tool::ALL {
            items.push((Btn::Tool(t), x, bs));
            x += bs + gap;
        }
        seps.push(x + sep / 2.0 - gap / 2.0);
        x += sep;
        for i in 0..PALETTE.len() {
            items.push((Btn::Color(i), x, bs * 0.8));
            x += bs * 0.8 + gap;
        }
        seps.push(x + sep / 2.0 - gap / 2.0);
        x += sep;
        for b in [Btn::Undo, Btn::Close, Btn::Done] {
            items.push((b, x, bs));
            x += bs + gap;
        }
        let w = (x - gap + pad).ceil() as i32;
        let h = (bs + pad * 2.0).ceil() as i32;

        let (sx, sy, sw, sh) = sel;
        let (mx, my, mw, mh) = screen; // monitor, na którym jest zaznaczenie
        let off = (10.0 * s) as i32;
        let (y, above) = if sy + sh + off + h <= my + mh {
            (sy + sh + off, false)
        } else if sy - off - h >= my {
            (sy - off - h, true)
        } else {
            (sy + sh - off - h, false)
        };
        let x = (sx + sw - w).clamp(mx, (mx + mw - w).max(mx));
        Self { x, y, w, h, items, seps, s, margin: (12.0 * s) as i32, above }
    }

    pub fn hit(&self, px: f32, py: f32) -> Option<Btn> {
        let (lx, ly) = (px - self.x as f32, py - self.y as f32);
        if ly < 0.0 || ly > self.h as f32 {
            return None;
        }
        self.items.iter().find(|(_, bx, bw)| lx >= *bx && lx <= bx + bw).map(|(b, _, _)| *b)
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && px <= (self.x + self.w) as f32 && py >= self.y as f32 && py <= (self.y + self.h) as f32
    }

    /// Rysuje pasek do pixmapy (z marginesem na cień).
    pub fn render(&self, tool: Tool, color: usize, hover: Option<Btn>) -> Option<Pixmap> {
        let m = self.margin as f32;
        let mut pm = Pixmap::new((self.w + 2 * self.margin) as u32, (self.h + 2 * self.margin) as u32)?;
        let t = Transform::identity();
        let mut paint = Paint::default();
        paint.anti_alias = true;
        let (w, h, s) = (self.w as f32, self.h as f32, self.s);

        // Miękki cień.
        for i in (1..=6).rev() {
            let e = i as f32 * 1.6 * s;
            if let Some(p) = rounded_rect_path(m - e, m - e + 3.0 * s, w + 2.0 * e, h + 2.0 * e, 12.0 * s + e) {
                paint.set_color_rgba8(0, 0, 0, 14);
                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            }
        }
        // Tło z delikatnym fioletowym gradientem.
        if let Some(p) = rounded_rect_path(m, m, w, h, 12.0 * s) {
            if let Some(shader) = tiny_skia::LinearGradient::new(
                tiny_skia::Point::from_xy(m, m),
                tiny_skia::Point::from_xy(m, m + h),
                vec![
                    tiny_skia::GradientStop::new(0.0, rgba(ov_hover(), 250)),
                    tiny_skia::GradientStop::new(1.0, rgba(ov_bg(), 250)),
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
        // Separatory.
        for sx in &self.seps {
            if let Some(r) = Rect::from_xywh(m + sx - 0.5 * s, m + 10.0 * s, 1.0 * s, h - 20.0 * s) {
                paint.set_color_rgba8(ov_border().0, ov_border().1, ov_border().2, 255);
                pm.fill_rect(r, &paint, t, None);
            }
        }
        // Przyciski.
        let pad = 6.0 * s;
        for &(btn, bx, bw) in &self.items {
            let (x0, y0) = (m + bx, m + pad);
            let bh = h - 2.0 * pad;
            let (cx, cy) = (x0 + bw / 2.0, y0 + bh / 2.0);
            let active = btn == Btn::Tool(tool);
            let bg = if active || btn == Btn::Done {
                Some(if hover == Some(btn) { accent_light() } else { accent() })
            } else if hover == Some(btn) {
                Some(ov_hover())
            } else {
                None
            };
            if let (Some(c), false) = (bg, matches!(btn, Btn::Color(_))) {
                if let Some(p) = rounded_rect_path(x0, y0, bw, bh, 8.0 * s) {
                    paint.set_color_rgba8(c.0, c.1, c.2, 255);
                    pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                }
            }
            match btn {
                Btn::Tool(tl) => icon_tool(&mut pm, tl, cx, cy, s, PALETTE[color]),
                Btn::Color(i) => {
                    let c = PALETTE[i];
                    let r = if hover == Some(btn) { 10.0 } else { 8.5 } * s;
                    if i == color {
                        if let Some(p) = PathBuilder::from_circle(cx, cy, 12.5 * s) {
                            paint.set_color_rgba8(ov_icon().0, ov_icon().1, ov_icon().2, 255);
                            pm.stroke_path(&p, &paint, &Stroke { width: 2.0 * s, ..Default::default() }, t, None);
                        }
                    }
                    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
                        paint.set_color_rgba8(c.0, c.1, c.2, 255);
                        pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                        paint.set_color_rgba8(255, 255, 255, 60);
                        pm.stroke_path(&p, &paint, &Stroke { width: 1.0 * s, ..Default::default() }, t, None);
                    }
                }
                Btn::Undo => icon_undo(&mut pm, cx, cy, s),
                Btn::Done => icon_check(&mut pm, cx, cy, s),
                Btn::Close => icon_close(&mut pm, cx, cy, s),
            }
        }
        Some(pm)
    }
}

fn rgba(c: Rgb, a: u8) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c.0, c.1, c.2, a)
}

fn icon_paint(c: Rgb, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    p.set_color_rgba8(c.0, c.1, c.2, a);
    p
}

fn line_stroke(w: f32) -> Stroke {
    Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }
}

fn stroke_pts(pm: &mut Pixmap, pts: &[(f32, f32)], cx: f32, cy: f32, s: f32, c: Rgb, a: u8, w: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx + pts[0].0 * s, cy + pts[0].1 * s);
    for p in &pts[1..] {
        pb.line_to(cx + p.0 * s, cy + p.1 * s);
    }
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &icon_paint(c, a), &line_stroke(w * s), Transform::identity(), None);
    }
}

fn icon_tool(pm: &mut Pixmap, tool: Tool, cx: f32, cy: f32, s: f32, color: Rgb) {
    let t = Transform::identity();
    match tool {
        Tool::Pen => {
            stroke_pts(pm, &[(-6.0, 6.0), (5.0, -5.0)], cx, cy, s, ov_icon(), 255, 3.2);
            stroke_pts(pm, &[(-7.0, 7.0), (-6.0, 6.0)], cx, cy, s, color, 255, 3.2);
        }
        Tool::Marker => {
            stroke_pts(pm, &[(-7.0, 3.0), (7.0, 3.0)], cx, cy, s, color, 170, 7.0);
            stroke_pts(pm, &[(-7.0, -3.0), (4.0, -3.0)], cx, cy, s, ov_icon(), 255, 1.6);
        }
        Tool::Line => stroke_pts(pm, &[(-7.0, 7.0), (7.0, -7.0)], cx, cy, s, ov_icon(), 255, 2.2),
        Tool::Arrow => {
            let p = icon_paint(ov_icon(), 255);
            draw_arrow(pm, &p, 2.2 * s, (cx - 7.0 * s, cy + 7.0 * s), (cx + 7.0 * s, cy - 7.0 * s));
        }
        Tool::Rect => {
            if let Some(r) = Rect::from_xywh(cx - 8.0 * s, cy - 6.0 * s, 16.0 * s, 12.0 * s) {
                let mut st = line_stroke(2.0 * s);
                st.line_join = LineJoin::Miter;
                pm.stroke_path(&PathBuilder::from_rect(r), &icon_paint(ov_icon(), 255), &st, t, None);
            }
        }
        Tool::Ellipse => {
            if let Some(p) = Rect::from_xywh(cx - 8.5 * s, cy - 6.5 * s, 17.0 * s, 13.0 * s).and_then(PathBuilder::from_oval) {
                pm.stroke_path(&p, &icon_paint(ov_icon(), 255), &line_stroke(2.0 * s), t, None);
            }
        }
    }
}

fn icon_undo(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 6.0 * s, cy - 2.0 * s);
    pb.cubic_to(cx + 2.0 * s, cy - 6.0 * s, cx + 9.0 * s, cy - 1.0 * s, cx + 6.0 * s, cy + 4.0 * s);
    pb.quad_to(cx + 4.0 * s, cy + 7.0 * s, cx, cy + 7.0 * s);
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &icon_paint(ov_icon(), 255), &line_stroke(2.2 * s), Transform::identity(), None);
    }
    stroke_pts(pm, &[(-2.0, -7.0), (-6.5, -2.0), (-1.0, 1.5)], cx, cy, s, ov_icon(), 255, 2.2);
}

fn icon_check(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    stroke_pts(pm, &[(-7.0, 0.5), (-2.5, 5.0), (7.0, -5.5)], cx, cy, s, ov_icon(), 255, 2.8);
}

fn icon_close(pm: &mut Pixmap, cx: f32, cy: f32, s: f32) {
    stroke_pts(pm, &[(-5.5, -5.5), (5.5, 5.5)], cx, cy, s, ov_icon(), 255, 2.2);
    stroke_pts(pm, &[(5.5, -5.5), (-5.5, 5.5)], cx, cy, s, ov_icon(), 255, 2.2);
}

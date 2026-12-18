//! Narzędzia do rysowania: pisak, zakreślacz, linia, strzałka, prostokąt, elipsa.

use crate::theme::Rgb;
use tiny_skia::{BlendMode, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Marker,
    Line,
    Arrow,
    Rect,
    Ellipse,
}

impl Tool {
    pub const ALL: [Tool; 6] = [Tool::Pen, Tool::Marker, Tool::Line, Tool::Arrow, Tool::Rect, Tool::Ellipse];

    pub fn is_freehand(self) -> bool {
        matches!(self, Tool::Pen | Tool::Marker)
    }
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub tool: Tool,
    pub color: Rgb,
    pub width: f32,
    /// Pisak/zakreślacz: wszystkie punkty. Pozostałe: [początek, koniec].
    pub pts: Vec<(f32, f32)>,
}

impl Shape {
    pub fn is_empty(&self) -> bool {
        if self.tool.is_freehand() {
            return self.pts.is_empty();
        }
        let (a, b) = (self.pts[0], self.pts[self.pts.len() - 1]);
        (a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0
    }

    /// Shift: linie co 45°, kwadrat / koło.
    pub fn constrain(tool: Tool, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        match tool {
            Tool::Line | Tool::Arrow => {
                let len = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                let step = std::f32::consts::FRAC_PI_4;
                let snapped = (ang / step).round() * step;
                (a.0 + len * snapped.cos(), a.1 + len * snapped.sin())
            }
            Tool::Rect | Tool::Ellipse => {
                let m = dx.abs().max(dy.abs());
                (a.0 + m * dx.signum(), a.1 + m * dy.signum())
            }
            _ => b,
        }
    }

    pub fn render(&self, pm: &mut Pixmap) {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(self.color.0, self.color.1, self.color.2, 255);
        let mut stroke = Stroke { width: self.width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        let t = Transform::identity();

        match self.tool {
            Tool::Pen | Tool::Marker => {
                if self.tool == Tool::Marker {
                    paint.set_color_rgba8(self.color.0, self.color.1, self.color.2, 150);
                    paint.blend_mode = BlendMode::Multiply;
                    stroke.width = self.width * 4.0;
                    stroke.line_cap = LineCap::Square;
                }
                if self.pts.len() == 1 {
                    let (x, y) = self.pts[0];
                    if let Some(p) = PathBuilder::from_circle(x, y, stroke.width / 2.0) {
                        pm.fill_path(&p, &paint, FillRule::Winding, t, None);
                    }
                    return;
                }
                if let Some(p) = smooth_path(&self.pts) {
                    pm.stroke_path(&p, &paint, &stroke, t, None);
                }
            }
            Tool::Line => {
                let (a, b) = (self.pts[0], self.pts[1]);
                let mut pb = PathBuilder::new();
                pb.move_to(a.0, a.1);
                pb.line_to(b.0, b.1);
                if let Some(p) = pb.finish() {
                    pm.stroke_path(&p, &paint, &stroke, t, None);
                }
            }
            Tool::Arrow => draw_arrow(pm, &paint, self.width, self.pts[0], self.pts[1]),
            Tool::Rect | Tool::Ellipse => {
                let (a, b) = (self.pts[0], self.pts[1]);
                let Some(r) = Rect::from_ltrb(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)) else { return };
                let path = if self.tool == Tool::Rect {
                    stroke.line_join = LineJoin::Miter;
                    Some(PathBuilder::from_rect(r))
                } else {
                    PathBuilder::from_oval(r)
                };
                if let Some(p) = path {
                    pm.stroke_path(&p, &paint, &stroke, t, None);
                }
            }
        }
    }
}

/// Wygładzona ścieżka przez punkty (krzywe przez środki odcinków).
fn smooth_path(pts: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    if pts.len() == 2 {
        pb.line_to(pts[1].0, pts[1].1);
    } else {
        for w in pts.windows(2).skip(1) {
            let (p, n) = (w[0], w[1]);
            pb.quad_to(p.0, p.1, (p.0 + n.0) / 2.0, (p.1 + n.1) / 2.0);
        }
        let last = pts[pts.len() - 1];
        pb.line_to(last.0, last.1);
    }
    pb.finish()
}

pub fn draw_arrow(pm: &mut Pixmap, paint: &Paint, width: f32, a: (f32, f32), b: (f32, f32)) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    let head = (width * 4.0).max(12.0).min(len);
    let half = head * 0.55;
    let base = (b.0 - ux * head, b.1 - uy * head);
    let t = Transform::identity();

    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(base.0 + ux * head * 0.3, base.1 + uy * head * 0.3);
    if let Some(p) = pb.finish() {
        let stroke = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
        pm.stroke_path(&p, paint, &stroke, t, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(b.0, b.1);
    pb.line_to(base.0 - uy * half, base.1 + ux * half);
    pb.line_to(base.0 + uy * half, base.1 - ux * half);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, paint, FillRule::Winding, t, None);
    }
}

//! Szybkie operacje na buforze ekranu (u32 = 0x00RRGGBB) i tekst.

use crate::theme::Rgb;
use tiny_skia::Pixmap;

pub struct Frame<'a> {
    pub buf: &'a mut [u32],
    pub w: i32,
    pub h: i32,
}

#[inline]
fn div255(v: u32) -> u32 {
    (v + 128 + ((v + 128) >> 8)) >> 8
}

#[inline]
pub fn pack(c: Rgb) -> u32 {
    ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32
}

/// Przyciemnia/rozjaśnia piksel: k = 0..=256.
#[inline]
pub fn scale_px(p: u32, k: u32) -> u32 {
    ((((p & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF) | ((((p & 0x0000_FF00) * k) >> 8) & 0x0000_FF00)
}

/// dst = src * k, na wszystkich rdzeniach (używane w animacjach przejścia).
pub fn scale_into(dst: &mut [u32], src: &[u32], k: u32) {
    if k >= 256 {
        dst.copy_from_slice(src);
        return;
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8);
    let chunk = dst.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (d, sr) in dst.chunks_mut(chunk).zip(src.chunks(chunk)) {
            s.spawn(move || {
                for (o, &p) in d.iter_mut().zip(sr) {
                    *o = scale_px(p, k);
                }
            });
        }
    });
}

#[inline]
fn blend(d: u32, c: Rgb, a: u32) -> u32 {
    let inv = 255 - a;
    let r = div255(((d >> 16) & 0xFF) * inv + c.0 as u32 * a);
    let g = div255(((d >> 8) & 0xFF) * inv + c.1 as u32 * a);
    let b = div255((d & 0xFF) * inv + c.2 as u32 * a);
    (r << 16) | (g << 8) | b
}

impl Frame<'_> {
    /// Prostokąt w jednolitym kolorze z przezroczystością (alpha 0..=255).
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, alpha: u32) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        if x0 >= x1 || y0 >= y1 || alpha == 0 {
            return;
        }
        let solid = pack(c);
        for yy in y0..y1 {
            let row = &mut self.buf[(yy * self.w + x0) as usize..(yy * self.w + x1) as usize];
            if alpha >= 255 {
                row.fill(solid);
            } else {
                for p in row {
                    *p = blend(*p, c, alpha);
                }
            }
        }
    }

    /// Obrys prostokąta (grubość t) na zewnątrz podanego obszaru.
    pub fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Rgb, alpha: u32) {
        self.fill_rect(x - t, y - t, w + 2 * t, t, c, alpha);
        self.fill_rect(x - t, y + h, w + 2 * t, t, c, alpha);
        self.fill_rect(x - t, y, t, h, c, alpha);
        self.fill_rect(x + w, y, t, h, c, alpha);
    }

    /// Prostokąt z gradientem: `horizontal` = kolor zmienia się w poziomie.
    /// `t0..t1` to fragment gradientu (0..1) przypadający na ten prostokąt.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_gradient(&mut self, x: i32, y: i32, w: i32, h: i32, c1: Rgb, c2: Rgb, t0: f32, t1: f32, horizontal: bool) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let lerp = |t: f32| -> u32 {
            let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u32;
            (l(c1.0, c2.0) << 16) | (l(c1.1, c2.1) << 8) | l(c1.2, c2.2)
        };
        for yy in y0..y1 {
            for xx in x0..x1 {
                let f = if horizontal { (xx - x) as f32 / w.max(1) as f32 } else { (yy - y) as f32 / h.max(1) as f32 };
                self.buf[(yy * self.w + xx) as usize] = lerp(t0 + (t1 - t0) * f);
            }
        }
    }

    /// Kopiuje wiersze z innego bufora tego samego rozmiaru (np. jasny zrzut).
    pub fn copy_region(&mut self, src: &[u32], x: i32, y: i32, w: i32, h: i32) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for yy in y0..y1 {
            let s = (yy * self.w + x0) as usize;
            let e = (yy * self.w + x1) as usize;
            self.buf[s..e].copy_from_slice(&src[s..e]);
        }
    }

    /// Nieprzezroczysty pixmap (wycinek z rysunkami) 1:1.
    pub fn blit_opaque(&mut self, pix: &Pixmap, x: i32, y: i32) {
        let (pw, ph) = (pix.width() as i32, pix.height() as i32);
        let data = pix.data();
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + pw).min(self.w), (y + ph).min(self.h));
        for yy in y0..y1 {
            let src_row = ((yy - y) * pw) as usize * 4;
            for xx in x0..x1 {
                let i = src_row + (xx - x) as usize * 4;
                self.buf[(yy * self.w + xx) as usize] =
                    ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | data[i + 2] as u32;
            }
        }
    }

    /// Pixmap z przezroczystością (premultiplied) z dodatkową nieprzezroczystością.
    pub fn blit_alpha(&mut self, pix: &Pixmap, x: i32, y: i32, opacity: u32) {
        if opacity == 0 {
            return;
        }
        let (pw, ph) = (pix.width() as i32, pix.height() as i32);
        let data = pix.data();
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + pw).min(self.w), (y + ph).min(self.h));
        for yy in y0..y1 {
            let src_row = ((yy - y) * pw) as usize * 4;
            for xx in x0..x1 {
                let i = src_row + (xx - x) as usize * 4;
                let mut a = data[i + 3] as u32;
                if a == 0 {
                    continue;
                }
                let (mut r, mut g, mut b) = (data[i] as u32, data[i + 1] as u32, data[i + 2] as u32);
                if opacity < 255 {
                    a = div255(a * opacity);
                    r = div255(r * opacity);
                    g = div255(g * opacity);
                    b = div255(b * opacity);
                }
                let d = &mut self.buf[(yy * self.w + xx) as usize];
                let inv = 255 - a;
                let nr = r + div255(((*d >> 16) & 0xFF) * inv);
                let ng = g + div255(((*d >> 8) & 0xFF) * inv);
                let nb = b + div255((*d & 0xFF) * inv);
                *d = (nr.min(255) << 16) | (ng.min(255) << 8) | nb.min(255);
            }
        }
    }

    /// Przeskalowany (najbliższy sąsiad) nieprzezroczysty pixmap — do animacji odlotu.
    pub fn blit_scaled(&mut self, pix: &Pixmap, dx: i32, dy: i32, dw: i32, dh: i32, opacity: u32) {
        if dw <= 0 || dh <= 0 || opacity == 0 {
            return;
        }
        let (sw, sh) = (pix.width() as i64, pix.height() as i64);
        let data = pix.data();
        let (x0, y0) = (dx.max(0), dy.max(0));
        let (x1, y1) = ((dx + dw).min(self.w), (dy + dh).min(self.h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let xmap: Vec<usize> =
            (x0..x1).map(|x| ((((x - dx) as i64 * sw) / dw as i64).min(sw - 1) as usize) * 4).collect();
        for yy in y0..y1 {
            let sy = (((yy - dy) as i64 * sh) / dh as i64).min(sh - 1) as usize;
            let src_row = sy * sw as usize * 4;
            let dst_row = (yy * self.w) as usize;
            for (j, &sx) in xmap.iter().enumerate() {
                let i = src_row + sx;
                if data[i + 3] == 0 {
                    continue; // przezroczyste (tryb odręczny)
                }
                let d = &mut self.buf[dst_row + x0 as usize + j];
                let c = (data[i], data[i + 1], data[i + 2]);
                *d = if opacity >= 255 { pack(c) } else { blend(*d, c, opacity) };
            }
        }
    }

    /// Miękki cień pod prostokątem (kilka półprzezroczystych warstw).
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32, spread: i32, opacity: u32) {
        let layers = spread.max(1);
        for i in (1..=layers).rev() {
            let a = (opacity * 14 / layers as u32).max(1);
            self.fill_rect(x - i, y - i + spread / 3, w + 2 * i, h + 2 * i, (0, 0, 0), a);
        }
    }
}

// ── Tekst ────────────────────────────────────────────────────────────────────

pub struct Text {
    font: Option<fontdue::Font>,
}

impl Text {
    pub fn load() -> Self {
        let candidates = [
            "C:\\Windows\\Fonts\\seguisb.ttf", // Segoe UI Semibold
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        let font = candidates.iter().find_map(|p| {
            let bytes = std::fs::read(p).ok()?;
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
        });
        Self { font }
    }

    pub fn measure(&self, s: &str, px: f32) -> f32 {
        let Some(f) = &self.font else { return 0.0 };
        s.chars().map(|c| f.metrics(c, px).advance_width).sum()
    }

    /// Rysuje tekst; `baseline` to linia bazowa.
    pub fn draw(&self, fr: &mut Frame, s: &str, x: f32, baseline: f32, px: f32, c: Rgb, alpha: u32) {
        let Some(f) = &self.font else { return };
        let mut pen = x;
        for ch in s.chars() {
            let (m, cov) = f.rasterize(ch, px);
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (baseline - m.height as f32 - m.ymin as f32).round() as i32;
            for row in 0..m.height as i32 {
                let yy = gy + row;
                if yy < 0 || yy >= fr.h {
                    continue;
                }
                for col in 0..m.width as i32 {
                    let xx = gx + col;
                    if xx < 0 || xx >= fr.w {
                        continue;
                    }
                    let a = div255(cov[(row * m.width as i32 + col) as usize] as u32 * alpha);
                    if a > 0 {
                        let d = &mut fr.buf[(yy * fr.w + xx) as usize];
                        *d = blend(*d, c, a);
                    }
                }
            }
            pen += m.advance_width;
        }
    }
}

// ── Zaokrąglone „pigułki” (podpisy, powiadomienia) ───────────────────────────

pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Pigułka z tekstem. Zwraca jej szerokość.
#[allow(clippy::too_many_arguments)]
pub fn pill(fr: &mut Frame, text: &Text, s: &str, x: f32, y: f32, px: f32, scale: f32, opacity: u32, accented: bool) -> f32 {
    use crate::theme::*;
    let pad_x = 12.0 * scale;
    let h = px * 1.9;
    let w = text.measure(s, px) + pad_x * 2.0;
    if let Some(mut pm) = Pixmap::new(w.ceil() as u32 + 2, h.ceil() as u32 + 2) {
        if let Some(path) = rounded_rect_path(1.0, 1.0, w, h, h / 2.0) {
            let mut paint = tiny_skia::Paint::default();
            paint.anti_alias = true;
            let bg = if accented { accent() } else { BG };
            paint.set_color_rgba8(bg.0, bg.1, bg.2, 238);
            pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
            paint.set_color_rgba8(BG_BORDER.0, BG_BORDER.1, BG_BORDER.2, 255);
            let stroke = tiny_skia::Stroke { width: 1.0, ..Default::default() };
            pm.stroke_path(&path, &paint, &stroke, tiny_skia::Transform::identity(), None);
        }
        fr.blit_alpha(&pm, x as i32 - 1, y as i32 - 1, opacity);
    }
    text.draw(fr, s, x + pad_x, y + h * 0.5 + px * 0.36, px, ICON, opacity);
    w
}

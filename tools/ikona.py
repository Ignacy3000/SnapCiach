# Ikona SnapCiach w stylu Glint/Fernnote: ciemny kafelek z poświatą + świecące różowe nożyczki.
# Użycie: python tools/ikona.py assets   (wymaga: pip install cairocffi pillow numpy)
# Potem: assets/snapciach.ico robi się z assets/icon.png (rozmiary 16–256).
import math, sys
import cairocffi as cairo
from PIL import Image, ImageFilter, ImageChops

S = 1024  # rysujemy w 2x i zmniejszamy
OUT = sys.argv[1]

def rounded(ctx, x, y, w, h, r):
    ctx.new_sub_path()
    ctx.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    ctx.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    ctx.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    ctx.arc(x + r, y + r, r, math.pi, 3 * math.pi / 2)
    ctx.close_path()

def surface_to_pil(surf):
    w, h = surf.get_width(), surf.get_height()
    buf = bytes(surf.get_data())
    im = Image.frombuffer("RGBA", (w, h), buf, "raw", "BGRA", 0, 1)
    # cairo trzyma kolory premultiplied — odwracamy
    r, g, b, a = im.split()
    import numpy as np
    arr = np.array(im).astype(np.float32)
    al = arr[..., 3:4] / 255.0
    arr[..., :3] = np.where(al > 0, arr[..., :3] / np.maximum(al, 1e-6), 0)
    return Image.fromarray(arr.clip(0, 255).astype("uint8"), "RGBA")

def radial(ctx, cx, cy, r, rgb, a):
    g = cairo.RadialGradient(cx, cy, 0, cx, cy, r)
    g.add_color_stop_rgba(0, *rgb, a)
    g.add_color_stop_rgba(0.55, *rgb, a * 0.45)
    g.add_color_stop_rgba(1, *rgb, 0)
    ctx.set_source(g)
    ctx.paint()

def hexc(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))

# ── Tło: kafelek ────────────────────────────────────────────────
bg = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
c = cairo.Context(bg)
m = 0.0
rounded(c, m, m, S - 2 * m, S - 2 * m, S * 0.215)
c.clip()
c.set_source_rgb(*hexc("#140a1a"))
c.paint()
radial(c, S * 0.22, S * 0.18, S * 0.72, hexc("#6d28d9"), 0.95)
radial(c, S * 0.84, S * 0.86, S * 0.62, hexc("#c0133f"), 0.85)
radial(c, S * 0.55, S * 0.52, S * 0.42, hexc("#a21caf"), 0.22)

# ── Znak: nożyczki (osobna warstwa, żeby dodać poświatę) ────────
glyph = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
g = cairo.Context(glyph)
cx, cy = S * 0.5, S * 0.53  # oś nożyczek

def blade(ctx, flip):
    # Ostrze wzdłuż lekko wygiętego „kręgosłupa”: szerokie przy osi, ostre na czubku.
    sx = -1 if flip else 1
    A = (-0.125, 0.19)   # przy uchwycie
    T = (0.205, -0.345)  # czubek
    pts_l, pts_r = [], []
    n = 40
    for i in range(n + 1):
        t = i / n
        x = A[0] + (T[0] - A[0]) * t
        y = A[1] + (T[1] - A[1]) * t
        bend = 0.025 * math.sin(math.pi * t)  # delikatne wygięcie
        dx, dy = T[0] - A[0], T[1] - A[1]
        L = math.hypot(dx, dy)
        px, py = dy / L, -dx / L  # prostopadła
        x += px * bend
        y += py * bend
        w = 0.040 * (1 - t) ** 0.75 + 0.002
        pts_l.append((x + px * w, y + py * w))
        pts_r.append((x - px * w * 0.55, y - py * w * 0.55))
    poly = pts_l + pts_r[::-1]
    ctx.move_to(cx + sx * poly[0][0] * S, cy + poly[0][1] * S)
    for (x, y) in poly[1:]:
        ctx.line_to(cx + sx * x * S, cy + y * S)
    ctx.close_path()

grad = cairo.LinearGradient(0, S * 0.15, 0, S * 0.85)
grad.add_color_stop_rgb(0, *hexc("#ffd3e6"))
grad.add_color_stop_rgb(0.45, *hexc("#ff7aa8"))
grad.add_color_stop_rgb(1, *hexc("#f0457a"))

for flip in (False, True):
    blade(g, flip)
    g.set_source(grad)
    g.fill()
# Uchwyty (kółka)
g.set_line_width(S * 0.052)
for sx in (-1, 1):
    hx, hy = cx + sx * S * 0.165, cy + S * 0.255
    g.new_sub_path()
    g.arc(hx, hy, S * 0.082, 0, 2 * math.pi)
    g.set_source(grad)
    g.stroke()
# Oś (śrubka)
g.arc(cx, cy, S * 0.027, 0, 2 * math.pi)
g.set_source_rgb(*hexc("#fff0f6"))
g.fill()

# Mała iskierka (jak w Glint) w prawym górnym rogu
def sparkle(ctx, x, y, r):
    k = r * 0.18
    ctx.move_to(x, y - r)
    ctx.curve_to(x + k * 0.4, y - k, x + k, y - k * 0.4, x + r, y)
    ctx.curve_to(x + k, y + k * 0.4, x + k * 0.4, y + k, x, y + r)
    ctx.curve_to(x - k * 0.4, y + k, x - k, y + k * 0.4, x - r, y)
    ctx.curve_to(x - k, y - k * 0.4, x - k * 0.4, y - k, x, y - r)
    ctx.close_path()

spark = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
sp = cairo.Context(spark)
sparkle(sp, S * 0.8, S * 0.2, S * 0.085)
sp.set_source_rgb(*hexc("#f6d0e4"))
sp.fill()

bg_im = surface_to_pil(bg)
gl_im = surface_to_pil(glyph)
sp_im = surface_to_pil(spark)

def glow_layer(im, radius, rgb, strength):
    a = im.split()[3].filter(ImageFilter.GaussianBlur(radius))
    a = a.point(lambda v: min(255, int(v * strength)))
    col = Image.new("RGBA", im.size, rgb + (0,))
    col.putalpha(a)
    return col

out = bg_im.copy()
out = Image.alpha_composite(out, glow_layer(gl_im, S * 0.055, (255, 60, 130), 0.85))
out = Image.alpha_composite(out, glow_layer(gl_im, S * 0.012, (255, 130, 180), 0.55))
out = Image.alpha_composite(out, gl_im)
# Jasny błysk na środku znaku (jak środek gwiazdy w Glint)
hl = cairo.ImageSurface(cairo.FORMAT_ARGB32, S, S)
h = cairo.Context(hl)
rg = cairo.RadialGradient(cx, cy, 0, cx, cy, S * 0.09)
rg.add_color_stop_rgba(0, 1, 1, 1, 0.7)
rg.add_color_stop_rgba(1, 1, 1, 1, 0)
h.set_source(rg)
h.paint()
hl_im = surface_to_pil(hl)
hl_im.putalpha(ImageChops.multiply(hl_im.split()[3], gl_im.split()[3].filter(ImageFilter.GaussianBlur(2))))
out = Image.alpha_composite(out, hl_im)
out = Image.alpha_composite(out, glow_layer(sp_im, S * 0.02, (255, 200, 230), 1.0))
out = Image.alpha_composite(out, sp_im)
# Przycięcie do kafelka (poświata nie wychodzi poza)
mask = bg_im.split()[3]
out.putalpha(ImageChops.multiply(out.split()[3], mask))
out.resize((512, 512), Image.LANCZOS).save(OUT + "/icon.png")

# Ikona do zasobnika: sam znak z poświatą, przezroczyste tło (jak tray.png w Glint)
tray = Image.new("RGBA", (S, S), (0, 0, 0, 0))
tray = Image.alpha_composite(tray, glow_layer(gl_im, S * 0.025, (255, 70, 140), 0.8))
tray = Image.alpha_composite(tray, gl_im)
tray = Image.alpha_composite(tray, hl_im)
bbox = tray.getbbox()
side = max(bbox[2] - bbox[0], bbox[3] - bbox[1])
cxb, cyb = (bbox[0] + bbox[2]) // 2, (bbox[1] + bbox[3]) // 2
tray = tray.crop((cxb - side // 2, cyb - side // 2, cxb + side // 2, cyb + side // 2))
tray.resize((256, 256), Image.LANCZOS).save(OUT + "/tray.png")

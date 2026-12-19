//! Kolory i czasy animacji SnapCiach — wszystko w jednym miejscu, łatwo zmienić.

/// Kolor jako (R, G, B).
pub type Rgb = (u8, u8, u8);

// ── Motywy — te same 10 co w Fernnote (app/ui/theme.js) ──────────────────────

pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    /// Główny akcent (Fernnote: acc), np. karmazyn.
    pub acc: Rgb,
    /// Drugi akcent (acc2), np. fiolet — początek gradientu.
    pub acc2: Rgb,
    /// Środek gradientu (mid).
    pub mid: Rgb,
    /// Kolory poświaty w tle.
    pub orbs: [Rgb; 3],
    /// Tło okna.
    pub bg: Rgb,
    /// Odcień kart.
    pub tint: Rgb,
    /// Kolor linii i tekstu.
    pub line: Rgb,
}

const fn h(x: u32) -> Rgb {
    (((x >> 16) & 255) as u8, ((x >> 8) & 255) as u8, (x & 255) as u8)
}

macro_rules! theme {
    ($key:literal, $name:literal, $acc:literal, $acc2:literal, $mid:literal, [$o1:literal, $o2:literal, $o3:literal], $bg:literal, $tint:expr, $line:expr) => {
        Theme { key: $key, name: $name, acc: h($acc), acc2: h($acc2), mid: h($mid), orbs: [h($o1), h($o2), h($o3)], bg: h($bg), tint: $tint, line: $line }
    };
}

pub const THEMES: [Theme; 10] = [
    theme!("ferrnote", "Ferrnote", 0xe11d48, 0x7c3aed, 0xb0249d, [0x6d28d9, 0xe11d48, 0xa21caf], 0x0e0812, (34, 18, 42), (230, 180, 255)),
    theme!("ocean", "Ocean", 0x06b6d4, 0x1e40af, 0x0284c7, [0x1e3a8a, 0x0891b2, 0x0e7490], 0x060b14, (16, 28, 46), (170, 220, 255)),
    theme!("las", "Las", 0x10b981, 0x166534, 0x059669, [0x14532d, 0x059669, 0x0f766e], 0x06100b, (16, 36, 26), (170, 255, 210)),
    theme!("zachod", "Zachód słońca", 0xf43f5e, 0xea580c, 0xfb7185, [0xc2410c, 0xe11d48, 0xd97706], 0x140a08, (44, 22, 18), (255, 200, 170)),
    theme!("wisnia", "Wiśnia", 0xe11d48, 0x881337, 0xbe123c, [0x7f1d1d, 0xbe123c, 0x881337], 0x12070a, (42, 14, 22), (255, 180, 195)),
    theme!("zorza", "Zorza", 0x22c55e, 0x7c3aed, 0x14b8a6, [0x6d28d9, 0x16a34a, 0x0d9488], 0x070c12, (18, 28, 38), (190, 240, 230)),
    theme!("neon", "Neon", 0xec4899, 0x06b6d4, 0xa855f7, [0x0891b2, 0xdb2777, 0x7c3aed], 0x07060f, (22, 18, 42), (220, 190, 255)),
    theme!("grafit", "Grafit", 0x94a3b8, 0x475569, 0x64748b, [0x334155, 0x475569, 0x1e293b], 0x0b0d10, (30, 34, 42), (210, 220, 235)),
    theme!("ksiezniczka", "Księżniczka", 0xe0959e, 0xf4c4c4, 0xeeb0b4, [0xf4c4c4, 0xe8a6ad, 0xf9d6d0], 0x140c0d, (46, 30, 32), (255, 215, 215)),
    theme!("zloto", "Złoto", 0xeab308, 0x92400e, 0xca8a04, [0x713f12, 0xa16207, 0x854d0e], 0x0c0a06, (38, 32, 18), (255, 230, 170)),
];

static CURRENT: std::sync::RwLock<usize> = std::sync::RwLock::new(0);

/// Ustawia motyw po nazwie. Stare nazwy z wersji < 0.7 też działają.
pub fn set_theme(name: &str) {
    let key = match name {
        "bordo" => "ferrnote",
        "fiolet" => "neon",
        "czerwien" => "wisnia",
        "niebieski" => "ocean",
        "zielen" => "las",
        other => other,
    };
    let i = THEMES.iter().position(|t| t.key == key).unwrap_or(0);
    if let Ok(mut c) = CURRENT.write() {
        *c = i;
    }
}

pub fn current() -> &'static Theme {
    &THEMES[CURRENT.read().map(|c| *c).unwrap_or(0)]
}

/// Mieszanie kolorów jak w Fernnote: a·(1−t) + b·t.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let l = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    (l(a.0, b.0), l(a.1, b.1), l(a.2, b.2))
}

/// Ciemny akcent (aktywne przyciski) = środek gradientu.
pub fn accent() -> Rgb {
    current().mid
}

/// Jasny akcent (ramka zaznaczenia).
pub fn accent_light() -> Rgb {
    current().acc
}

/// Poświata / początek gradientu.
pub fn glow() -> Rgb {
    current().acc2
}

/// Gradient przycisków (Fernnote: acc2 → mid → acc).
pub fn gradient() -> [Rgb; 3] {
    let t = current();
    [t.acc2, t.mid, t.acc]
}

// Kolory pochodne — te same wzory co applyTheme() w Fernnote (tryb ciemny).

/// Tło okna (--bg).
pub fn window_bg() -> Rgb {
    current().bg
}

/// Pełne tło paneli i pasków (--surface-solid).
pub fn surface_solid() -> Rgb {
    let t = current();
    mix(t.bg, t.tint, 0.85)
}

/// Tekst (--text).
pub fn text_col() -> Rgb {
    mix((255, 255, 255), current().line, 0.12)
}

/// Przygaszony tekst (--muted).
pub fn muted() -> Rgb {
    let t = current();
    mix(t.line, t.tint, 0.38)
}

/// Bardzo przygaszony tekst (--faint).
pub fn faint() -> Rgb {
    let t = current();
    mix(t.line, t.tint, 0.62)
}

/// Tło pasków w nakładce.
pub fn ov_bg() -> Rgb {
    surface_solid()
}

/// Obwódki i separatory w nakładce (--line-2 na tle panelu).
pub fn ov_border() -> Rgb {
    mix(surface_solid(), current().line, 0.16)
}

/// Przycisk pod kursorem w nakładce.
pub fn ov_hover() -> Rgb {
    mix(surface_solid(), current().line, 0.09)
}

/// Ikony i tekst w nakładce.
pub fn ov_icon() -> Rgb {
    text_col()
}

/// Narożniki zaznaczenia.
pub fn ov_corner() -> Rgb {
    mix((255, 255, 255), current().acc, 0.1)
}

// ── Kolory do rysowania (klawisze 1–7) ───────────────────────────────────────
pub const PALETTE: [Rgb; 7] = [
    (0xD0, 0x24, 0x3F), // karmazyn
    (0x8E, 0x44, 0xD0), // fiolet
    (0xF5, 0xC4, 0x00), // żółty
    (0x2F, 0xBF, 0x71), // zielony
    (0x2F, 0x80, 0xED), // niebieski
    (0xFF, 0xFF, 0xFF), // biały
    (0x14, 0x10, 0x18), // czarny
];

/// Przyciemnienie tła nakładki (0..=256, mniej = ciemniej).
pub const DIM: u32 = 105;

// ── Animacje (milisekundy) ───────────────────────────────────────────────────
pub const FADE_IN_MS: f32 = 160.0; // płynne przyciemnienie ekranu
pub const TOOLBAR_IN_MS: f32 = 220.0; // wjazd paska + narożniki zaznaczenia
pub const OUTRO_MS: f32 = 780.0; // odlot wycinka do rogu + powiadomienie

/// Wygładzenie ruchu (szybko na początku, miękko na końcu).
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

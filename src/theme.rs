//! Kolory i czasy animacji SnapCiach — wszystko w jednym miejscu, łatwo zmienić.

/// Kolor jako (R, G, B).
pub type Rgb = (u8, u8, u8);

// ── Motyw aplikacji: ciemny fiolet + ciemna czerwień ─────────────────────────
// Paleta wspólna z Fernnote (ten sam styl obu aplikacji).
pub const BG: Rgb = (0x1C, 0x10, 0x23); // tło paneli (Fernnote: --surface-solid)
pub const BG_BORDER: Rgb = (0x3B, 0x2B, 0x45); // obwódka / separatory (--line-2)
pub const HOVER: Rgb = (0x34, 0x1A, 0x3E); // przycisk pod kursorem (--surface-2)
pub const ICON: Rgb = (0xF6, 0xEC, 0xF8); // ikony i tekst (--text)
pub const CORNER: Rgb = (0xFF, 0xE8, 0xF3); // narożniki zaznaczenia

// ── Kolory akcentu — do wyboru w Ustawieniach (motyw) ────────────────────────

/// (nazwa w ustawieniach, akcent, jasny akcent / ramka, poświata)
pub const THEMES: [(&str, &str, Rgb, Rgb, Rgb); 5] = [
    ("bordo", "Fernnote", (0xB0, 0x24, 0x9D), (0xE1, 0x1D, 0x48), (0x7C, 0x3A, 0xED)),
    ("fiolet", "Fiolet", (0x5E, 0x2A, 0x91), (0x9D, 0x5B, 0xE0), (0xC4, 0x2B, 0x4A)),
    ("czerwien", "Czerwień", (0x9E, 0x10, 0x20), (0xE0, 0x28, 0x3E), (0xE0, 0x28, 0x3E)),
    ("niebieski", "Niebieski", (0x1F, 0x4F, 0xA8), (0x3D, 0x8B, 0xFF), (0x6B, 0x4F, 0xD8)),
    ("zielen", "Zieleń", (0x1E, 0x7A, 0x4C), (0x2F, 0xBF, 0x71), (0x1F, 0x9E, 0x8A)),
];

static CURRENT: std::sync::RwLock<usize> = std::sync::RwLock::new(0);

/// Ustawia motyw po nazwie (np. "bordo"). Nieznana nazwa = domyślny.
pub fn set_theme(name: &str) {
    let i = THEMES.iter().position(|t| t.0 == name).unwrap_or(0);
    if let Ok(mut c) = CURRENT.write() {
        *c = i;
    }
}

fn cur() -> &'static (&'static str, &'static str, Rgb, Rgb, Rgb) {
    &THEMES[CURRENT.read().map(|c| *c).unwrap_or(0)]
}

/// Ciemny akcent (aktywne przyciski).
pub fn accent() -> Rgb {
    cur().2
}

/// Jasny akcent (ramka zaznaczenia).
pub fn accent_light() -> Rgb {
    cur().3
}

/// Poświata wokół zaznaczenia.
pub fn glow() -> Rgb {
    cur().4
}

/// Gradient przycisków (jak w Fernnote: fiolet → śliwka → karmazyn).
pub fn gradient() -> [Rgb; 3] {
    [glow(), accent(), accent_light()]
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

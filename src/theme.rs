//! Kolory i czasy animacji SnapCiach — wszystko w jednym miejscu, łatwo zmienić.

/// Kolor jako (R, G, B).
pub type Rgb = (u8, u8, u8);

// ── Motyw aplikacji: ciemny fiolet + ciemna czerwień ─────────────────────────
pub const BG: Rgb = (0x1B, 0x0E, 0x26); // tło paska narzędzi
pub const BG_BORDER: Rgb = (0x3E, 0x20, 0x55); // obwódka / separatory
pub const HOVER: Rgb = (0x3A, 0x1F, 0x52); // przycisk pod kursorem
pub const ACCENT: Rgb = (0x8E, 0x1B, 0x30); // ciemna czerwień (aktywne)
pub const ACCENT_LIGHT: Rgb = (0xC4, 0x2B, 0x4A); // ramka zaznaczenia
pub const GLOW: Rgb = (0x7A, 0x2E, 0xB0); // fioletowa poświata wokół zaznaczenia
pub const ICON: Rgb = (0xEE, 0xE6, 0xF5); // ikony i tekst
pub const CORNER: Rgb = (0xF3, 0xE9, 0xFF); // narożniki zaznaczenia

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

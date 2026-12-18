//! Główne okno SnapCiach: po lewej „Ostatnie wycinki”, po prawej wszystkie ustawienia razem.
//! Płynne efekty: przyciski łagodnie zmieniają kolor i świecą, miniaturka po najechaniu się
//! podświetla, a po chwili powiększa (z przyciskami), nowe wycinki „wpadają” z animacją, dźwięki.
//! Okno to osobny proces; wycinaniem zajmuje się program w tle (agent) — rozmawiają przez ipc.rs.

use crate::config::{self, AppTarget, Config};
use crate::modebar::{mode_icon, SnipMode};
use crate::sounds::{self, Sound};
use crate::theme::{self, Rgb};
use crate::{icons, ipc, update, winutil};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, Id, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "SnapCiach";

// ── Kolory okna ──────────────────────────────────────────────────────────────

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}
const WIN_BG: Color32 = Color32::from_rgb(0x12, 0x09, 0x1A);
const CARD: Color32 = Color32::from_rgb(0x1E, 0x10, 0x2B);
const CARD_HI: Color32 = Color32::from_rgb(0x2B, 0x17, 0x3D);
const LINE: Color32 = Color32::from_rgb(0x34, 0x1C, 0x48);
const TEXT: Color32 = Color32::from_rgb(0xEE, 0xE6, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x9C, 0x88, 0xB0);

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

fn alpha(col: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn ease(t: f32) -> f32 {
    theme::ease_out_cubic(t)
}

const UV: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

// ── Dźwięk przy najechaniu (jeden na wejście kursora, nie częściej niż co 60 ms) ──

fn hover_sound(ui: &egui::Ui, resp: &egui::Response) {
    let id = resp.id.with("hs");
    let now_in = resp.hovered();
    let was = ui.ctx().data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if now_in != was {
        ui.ctx().data_mut(|d| d.insert_temp(id, now_in));
        if now_in {
            let last = ui.ctx().data_mut(|d| d.get_temp::<f64>(Id::unique("hs-last")).unwrap_or(0.0));
            let t = ui.ctx().input(|i| i.time);
            if t - last > 0.06 {
                ui.ctx().data_mut(|d| d.insert_temp(Id::unique("hs-last"), t));
                sounds::play(Sound::Hover);
            }
        }
    }
}

/// Miękka poświata wokół prostokąta.
fn glow(p: &egui::Painter, r: Rect, radius: f32, col: Color32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    for i in 1..=5 {
        let e = i as f32 * 2.2;
        p.rect_filled(r.expand(e), radius + e, alpha(col, strength * 0.10 / i as f32));
    }
}

// ── Własne widżety z animacjami ──────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Normal,
    Ghost,
    Danger,
}

/// Przycisk z płynną zmianą koloru, poświatą i „wciśnięciem”.
fn button(ui: &mut egui::Ui, text: &str, icon: Option<&TextureHandle>, size: Vec2, kind: Kind) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    hover_sound(ui, &resp);
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.16);
    let down = ctx.animate_bool_with_time(resp.id.with("down"), resp.is_pointer_button_down_on(), 0.07);
    let accent = c(theme::accent());
    let light = c(theme::accent_light());
    let (base, hov, border) = match kind {
        Kind::Primary => (accent, light, light),
        Kind::Normal => (CARD_HI, c(theme::HOVER), LINE),
        Kind::Ghost => (Color32::TRANSPARENT, alpha(c(theme::HOVER), 0.9), Color32::TRANSPARENT),
        Kind::Danger => (CARD_HI, Color32::from_rgb(0x6E, 0x14, 0x22), LINE),
    };
    let r = rect.shrink(down * 1.5);
    let radius = (r.height() * 0.32).min(12.0);
    let p = ui.painter();
    glow(p, r, radius, light, h * if kind == Kind::Primary { 1.4 } else { 0.7 });
    p.rect_filled(r, radius, mix(base, hov, h));
    let bcol = mix(border, light, h * 0.8);
    if bcol.a() > 0 {
        p.rect_stroke(r, radius, Stroke::new(1.0, bcol), egui::StrokeKind::Inside);
    }
    let font = egui::FontId::proportional(if size.y >= 40.0 { 16.5 } else { 14.0 });
    let tcol = if kind == Kind::Primary { Color32::WHITE } else { mix(TEXT, Color32::WHITE, h) };
    let galley = p.layout_no_wrap(text.to_string(), font, tcol);
    let icon_w = if icon.is_some() { size.y * 0.5 + 8.0 } else { 0.0 };
    let total = icon_w + galley.size().x;
    let mut x = r.center().x - total / 2.0;
    if let Some(t) = icon {
        let s = size.y * 0.5;
        let ir = Rect::from_min_size(egui::pos2(x, r.center().y - s / 2.0), Vec2::splat(s));
        p.image(t.id(), ir, UV, Color32::WHITE);
        x += icon_w;
    }
    p.galley(egui::pos2(x, r.center().y - galley.size().y / 2.0), galley, tcol);
    if resp.clicked() {
        sounds::play(Sound::Click);
    }
    resp
}

/// Przełącznik wł./wył. z przesuwaną kulką.
fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(42.0, 24.0), Sense::click());
        hover_sound(ui, &resp);
        if resp.clicked() {
            *on = !*on;
            changed = true;
            sounds::play(Sound::Click);
        }
        let ctx = ui.ctx();
        let t = ctx.animate_bool_with_time(resp.id, *on, 0.18);
        let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.15);
        let p = ui.painter();
        let track = mix(Color32::from_rgb(0x3A, 0x2A, 0x48), c(theme::accent()), t);
        glow(p, rect, 12.0, c(theme::accent_light()), h * 0.6);
        p.rect_filled(rect, 12.0, mix(track, c(theme::accent_light()), h * 0.25 * t));
        let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
        p.circle_filled(egui::pos2(x, rect.center().y), 8.5 + h, Color32::WHITE);
        let lr = ui.add(egui::Label::new(RichText::new(label).color(TEXT)).sense(Sense::click()));
        if lr.clicked() {
            *on = !*on;
            changed = true;
            sounds::play(Sound::Click);
        }
    });
    changed
}

/// Nagłówek sekcji ustawień.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(4.0, 16.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, c(theme::accent_light()));
        ui.label(RichText::new(title).size(15.5).strong().color(TEXT));
    });
    ui.add_space(4.0);
}

/// Skrót pokazany jako „klawisze”: [Ctrl] + [Shift] + [S].
fn keycaps(ui: &mut egui::Ui, hotkey: &str, active: bool) -> egui::Response {
    let parts: Vec<String> = if hotkey.trim().is_empty() {
        vec!["brak".into()]
    } else {
        pretty_hotkey(hotkey).split(" + ").map(|s| s.to_string()).collect()
    };
    let font = egui::FontId::proportional(14.0);
    let widths: Vec<f32> = parts
        .iter()
        .map(|s| ui.painter().layout_no_wrap(s.clone(), font.clone(), TEXT).size().x + 18.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + (parts.len().saturating_sub(1)) as f32 * 16.0 + 16.0;
    let w = if active { 230.0 } else { total.max(150.0) };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 36.0), Sense::click());
    hover_sound(ui, &resp);
    let ctx = ui.ctx();
    let h = ctx.animate_bool_with_time(resp.id, resp.hovered() || active, 0.15);
    let p = ui.painter();
    glow(p, rect, 10.0, c(theme::accent_light()), h * 0.8);
    p.rect_filled(rect, 10.0, mix(CARD_HI, c(theme::HOVER), h));
    p.rect_stroke(rect, 10.0, Stroke::new(1.0, mix(LINE, c(theme::accent_light()), h)), egui::StrokeKind::Inside);
    if active {
        let t = ctx.input(|i| i.time) as f32;
        let a = 0.55 + 0.45 * (t * 4.0).sin();
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "Naciśnij skrót…  (Esc = anuluj)", font, alpha(Color32::WHITE, a));
        ctx.request_repaint();
        return resp;
    }
    let mut x = rect.center().x - (total - 16.0) / 2.0;
    for (i, (s, w)) in parts.iter().zip(&widths).enumerate() {
        if i > 0 {
            p.text(egui::pos2(x + 8.0, rect.center().y), egui::Align2::CENTER_CENTER, "+", font.clone(), MUTED);
            x += 16.0;
        }
        let kr = Rect::from_min_size(egui::pos2(x, rect.top() + 6.0), egui::vec2(*w, 24.0));
        p.rect_filled(kr.translate(egui::vec2(0.0, 2.0)), 6.0, Color32::from_rgb(0x0E, 0x06, 0x14));
        p.rect_filled(kr, 6.0, Color32::from_rgb(0x3A, 0x22, 0x50));
        p.text(kr.center(), egui::Align2::CENTER_CENTER, s, font.clone(), TEXT);
        x += w;
    }
    if resp.clicked() {
        sounds::play(Sound::Click);
    }
    resp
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

/// Stan aktualizacji pokazywany na dole okna.
enum Upd {
    Idle,
    Checking,
    Latest,
    Available(update::Available),
    Installing,
    Done(String),
    Error(String),
}

struct AppDraft {
    name: String,
    exe: String,
    title: String,
    open: String,
    color: [u8; 3],
}

impl AppDraft {
    fn from(t: &AppTarget) -> Self {
        Self { name: t.name.clone(), exe: t.exe.join(", "), title: t.title.join(", "), open: t.open.clone(), color: t.color }
    }
    fn to_target(&self) -> AppTarget {
        let split = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        AppTarget { name: self.name.trim().to_string(), exe: split(&self.exe), title: split(&self.title), open: self.open.trim().to_string(), color: self.color }
    }
}

struct HistItem {
    path: PathBuf,
    tex: Option<TextureHandle>,
    loading: bool,
    /// Kiedy pojawił się w oknie (animacja „wpadania”).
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
    opened: Instant,
    icons: Vec<(SnipMode, TextureHandle)>,
    logo: Option<TextureHandle>,
    scissors: Option<TextureHandle>,
    upd: Upd,
    show_notes: bool,
    /// Wersja programu w tle (jeśli zaktualizował się sam, a okno jest jeszcze stare).
    agent_version: Option<String>,
}

fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let accent = c(theme::accent());
    let light = c(theme::accent_light());
    v.panel_fill = WIN_BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x0E, 0x06, 0x14);
    v.faint_bg_color = CARD;
    v.hyperlink_color = light;
    v.selection.bg_fill = accent;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(TEXT);
    let r = CornerRadius::same(8);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.hovered.bg_fill = c(theme::HOVER);
    v.widgets.hovered.weak_bg_fill = c(theme::HOVER);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, light);
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = accent;
    v.widgets.active.bg_stroke = Stroke::new(1.0, light);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(19.0));
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
        s.animation_time = 0.15;
    });
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts.font_data.insert("segoe".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "segoe".into());
        }
    }
    ctx.set_fonts(fonts);
}

fn texture_from_pixmap(ctx: &egui::Context, name: &str, pm: tiny_skia::Pixmap) -> TextureHandle {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let rgba = pm.take_demultiplied();
    ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR)
}

fn icon_texture(ctx: &egui::Context, name: &str, draw: impl FnOnce(&mut tiny_skia::Pixmap)) -> Option<TextureHandle> {
    let mut pm = tiny_skia::Pixmap::new(48, 48)?;
    draw(&mut pm);
    Some(texture_from_pixmap(ctx, name, pm))
}

fn draw_scissors(pm: &mut tiny_skia::Pixmap) {
    use tiny_skia::*;
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(255, 255, 255, 255);
    let st = Stroke { width: 3.6, line_cap: LineCap::Round, ..Default::default() };
    for (cx, cy) in [(14.0, 34.0), (34.0, 34.0)] {
        if let Some(p) = PathBuilder::from_circle(cx, cy, 6.5) {
            pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
        }
    }
    for (a, b) in [((18.5, 29.5), (36.0, 6.0)), ((29.5, 29.5), (12.0, 6.0))] {
        let mut pb = PathBuilder::new();
        pb.move_to(a.0, a.1);
        pb.line_to(b.0, b.1);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
        }
    }
}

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
        return "brak".into();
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

impl WinApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let cfg = Config::load();
        theme::set_theme(&cfg.theme);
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
        // Ikonki aplikacji z komputera (w tle).
        let apps = cfg.apps.clone();
        let t = tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            icons::refresh(&apps, false);
            let _ = t.send(Msg::IconsReady);
            c2.request_repaint();
        });

        let icons = SnipMode::ALL
            .iter()
            .filter_map(|&m| icon_texture(ctx, m.key(), |pm| mode_icon(pm, m, 24.0, 24.0, 1.6)).map(|t| (m, t)))
            .collect();
        let logo = Some(ctx.load_texture(
            "logo",
            ColorImage::from_rgba_unmultiplied([64, 64], &crate::platform::app_icon_rgba(64)),
            egui::TextureOptions::LINEAR,
        ));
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
            opened: Instant::now(),
            icons,
            logo,
            scissors: icon_texture(ctx, "nozyczki", draw_scissors),
            upd: Upd::Idle,
            show_notes: false,
            agent_version: None,
        };
        app.load_app_icons(ctx);
        // Od razu po otwarciu sprawdź, czy jest nowa wersja.
        if update::REPO.is_some() {
            app.check_updates(ctx);
        }
        app
    }

    fn load_app_icons(&mut self, ctx: &egui::Context) {
        self.app_icons.clear();
        for a in &self.apps {
            if let Some(img) = icons::load(&a.name) {
                let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                self.app_icons.insert(a.name.clone(), ctx.load_texture(format!("app-{}", a.name), ci, egui::TextureOptions::LINEAR));
            }
        }
    }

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
            // Najpierw przez program w tle (on też uruchomi się w nowej wersji); gdy nie działa — tutaj.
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

    /// Pasek aktualizacji (prawa strona dolnego paska).
    fn update_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let time = ctx.input(|i| i.time) as f32;
        // Program w tle już się zaktualizował, a okno jest stare.
        if let Some(av) = self.agent_version.clone().filter(|v| update::is_newer(v, update::VERSION)) {
            if !matches!(self.upd, Upd::Done(_)) {
                self.upd = Upd::Done(av);
            }
        }
        match &self.upd {
            Upd::Idle | Upd::Latest | Upd::Error(_) => {
                if button(ui, "Sprawdź aktualizacje", None, egui::vec2(160.0, 28.0), Kind::Normal).clicked() {
                    self.check_updates(&ctx);
                }
                let (txt, col) = match &self.upd {
                    Upd::Latest => (format!("Wersja {} · najnowsza", update::VERSION), Color32::from_rgb(0x2F, 0xBF, 0x71)),
                    Upd::Error(e) => (format!("Wersja {} · {}", update::VERSION, e), MUTED),
                    _ => (format!("Wersja {}", update::VERSION), MUTED),
                };
                ui.label(RichText::new(txt).size(12.5).color(col));
            }
            Upd::Checking => {
                let dots = ".".repeat(1 + (time * 3.0) as usize % 3);
                ui.label(RichText::new(format!("Sprawdzam aktualizacje{dots}")).size(12.5).color(TEXT));
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            Upd::Available(a) => {
                let a = a.clone();
                if button(ui, "Zainstaluj", None, egui::vec2(110.0, 28.0), Kind::Primary).clicked() {
                    self.install_update(&ctx);
                }
                let notes_btn = button(ui, if self.show_notes { "Ukryj zmiany" } else { "Co nowego?" }, None, egui::vec2(110.0, 28.0), Kind::Ghost);
                if notes_btn.clicked() {
                    self.show_notes = !self.show_notes;
                }
                let pulse = 0.5 + 0.5 * (time * 3.0).sin();
                let g = ui.painter().layout_no_wrap(format!("Nowa wersja {}", a.version), egui::FontId::proportional(13.5), Color32::WHITE);
                let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(24.0, 10.0), Sense::hover());
                glow(ui.painter(), r, 10.0, c(theme::accent_light()), 0.6 + 0.6 * pulse);
                ui.painter().rect_filled(r, 10.0, c(theme::HOVER));
                ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                ctx.request_repaint_after(Duration::from_millis(50));
                // Lista zmian nad paskiem.
                let t = ctx.animate_bool_with_time(Id::unique("notes"), self.show_notes, 0.18);
                if t > 0.01 {
                    let w = 380.0;
                    let pos = egui::pos2(notes_btn.rect.right() - w, notes_btn.rect.top() - 14.0 - 220.0 * ease(t));
                    egui::Area::new(Id::unique("notes-area")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
                        ui.set_opacity(t);
                        egui::Frame::new().fill(CARD_HI).corner_radius(12).stroke(Stroke::new(1.0, c(theme::accent_light()))).inner_margin(14).show(ui, |ui| {
                            ui.set_width(w - 28.0);
                            ui.label(RichText::new(format!("Co nowego w {}", a.version)).size(15.0).strong());
                            egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                                let notes = if a.notes.is_empty() { "Poprawki i ulepszenia.".to_string() } else { a.notes.clone() };
                                for line in notes.lines() {
                                    let l = line.trim();
                                    if l.is_empty() || l.starts_with("Pobierz") {
                                        continue;
                                    }
                                    let l = l.trim_start_matches(['-', '*', '#']).trim();
                                    ui.label(RichText::new(format!("•  {l}")).color(TEXT));
                                }
                            });
                        });
                    });
                }
            }
            Upd::Installing => {
                let (r, _) = ui.allocate_exact_size(egui::vec2(140.0, 6.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, 3.0, LINE);
                let x = (time * 0.9).fract();
                let seg = Rect::from_min_size(egui::pos2(r.left() + (r.width() - 50.0) * x, r.top()), egui::vec2(50.0, r.height()));
                p.rect_filled(seg, 3.0, c(theme::accent_light()));
                ui.label(RichText::new("Pobieram i instaluję…").size(12.5).color(TEXT));
                ctx.request_repaint_after(Duration::from_millis(30));
            }
            Upd::Done(v) => {
                let v = v.clone();
                if button(ui, "Uruchom ponownie", None, egui::vec2(150.0, 28.0), Kind::Primary).clicked() {
                    update::restart_window();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.label(RichText::new(format!("Zainstalowano wersję {v}")).size(12.5).color(Color32::from_rgb(0x2F, 0xBF, 0x71)));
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

    fn icon(&self, m: SnipMode) -> Option<&TextureHandle> {
        self.icons.iter().find(|(k, _)| *k == m).map(|(_, t)| t)
    }

    fn hotkeys_text(&self) -> String {
        let list: Vec<String> = self.cfg.hotkeys.iter().filter(|h| !h.trim().is_empty()).map(|h| pretty_hotkey(h)).collect();
        if list.is_empty() { "brak".into() } else { list.join("  lub  ") }
    }

    // ── Zapis ustawień (automatyczny, chwilę po zmianie) ────────────────────

    fn save_now(&mut self) {
        self.dirty_at = None;
        self.cfg.apps = self.apps.iter().map(AppDraft::to_target).filter(|a| !a.name.is_empty()).collect();
        let mut to_save = self.cfg.clone();
        to_save.hotkeys.retain(|h| !h.trim().is_empty());
        if to_save.hotkeys.is_empty() {
            to_save.hotkeys = config::default_hotkeys();
        }
        if let Err(e) = to_save.save() {
            self.toast(format!("Nie udało się zapisać: {e}"));
            return;
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let msg = match ipc::send("reload", Duration::from_secs(5)) {
                Ok(r) if r == "ok" => "Zapisano".to_string(),
                Ok(r) => format!("Skrót nie działa: {}", r.trim_start_matches("err ")),
                Err(_) => "Zapisano".to_string(),
            };
            let _ = tx.send(Msg::Toast(msg));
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
                ipc::send(&format!("snip {mode}"), Duration::from_secs(60 * 60)).unwrap_or_else(|e| format!("err {e}"))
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
                // Przy otwarciu okna — kaskada; później — nowy wycinek „wpada”.
                let born = if self.first_scan { now + Duration::from_millis(40 * i as u64) } else { now };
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
            cb.set_image(arboard::ImageData {
                width: rgba.width() as usize,
                height: rgba.height() as usize,
                bytes: std::borrow::Cow::Owned(rgba.into_raw()),
            })
            .map_err(|e| e.to_string())
        });
        match res {
            Ok(()) => {
                sounds::play(Sound::Snip);
                self.toast("Skopiowano do schowka");
            }
            Err(e) => self.toast(format!("Nie udało się skopiować: {e}")),
        }
    }

    fn save_as(&mut self, p: &PathBuf) {
        let dir = self.cfg.save_dir();
        let _ = std::fs::create_dir_all(&dir);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "SnapCiach.png".into());
        if let Some(dest) = rfd::FileDialog::new()
            .set_title("Zapisz wycinek — SnapCiach")
            .set_directory(&dir)
            .set_file_name(name)
            .add_filter("Obraz PNG", &["png"])
            .save_file()
        {
            match std::fs::copy(p, &dest) {
                Ok(_) => self.toast("Zapisano"),
                Err(e) => self.toast(format!("Błąd zapisu: {e}")),
            }
        }
    }

    // ── Pasek u góry: logo, Wytnij, tryby ───────────────────────────────────

    fn header(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.set_height(52.0);
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(32.0, 32.0)));
            }
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("SnapCiach").size(19.0).strong().color(TEXT));
                ui.label(RichText::new(format!("Skrót: {}", self.hotkeys_text())).size(12.0).color(MUTED));
            });
            ui.add_space(18.0);
            let sc = self.scissors.clone();
            let snip_text = if self.snipping { "Wycinam…" } else { "Wytnij" };
            if button(ui, snip_text, sc.as_ref(), egui::vec2(150.0, 44.0), Kind::Primary).clicked() && !self.snipping {
                self.snip(&ctx);
            }
            ui.add_space(10.0);
            self.mode_switch(ui);
        });
    }

    /// Przełącznik trybów z przesuwanym podświetleniem.
    fn mode_switch(&mut self, ui: &mut egui::Ui) {
        let seg = egui::vec2(122.0, 44.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(seg.x * 4.0 + 8.0, seg.y), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(rect, 13.0, CARD);
        p.rect_stroke(rect, 13.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        let current = SnipMode::ALL.iter().position(|m| *m == self.mode()).unwrap_or(0);
        let pos = ui.ctx().animate_value_with_time(Id::unique("mode-slide"), current as f32, 0.22);
        let inner = seg - egui::vec2(0.0, 8.0);
        let hl = Rect::from_min_size(egui::pos2(rect.left() + 4.0 + pos * seg.x, rect.top() + 4.0), inner);
        glow(&p, hl, 10.0, c(theme::accent_light()), 0.9);
        p.rect_filled(hl, 10.0, c(theme::accent()));
        for (i, m) in SnipMode::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(egui::pos2(rect.left() + 4.0 + i as f32 * seg.x, rect.top() + 4.0), inner);
            let resp = ui.interact(r, Id::unique(("mode", i)), Sense::click()).on_hover_text(m.hint());
            hover_sound(ui, &resp);
            let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && i != current, 0.15);
            if h > 0.0 {
                p.rect_filled(r, 10.0, alpha(c(theme::HOVER), h));
            }
            let tcol = if i == current { Color32::WHITE } else { mix(MUTED, TEXT, h) };
            if let Some(t) = self.icon(m) {
                let ir = Rect::from_center_size(egui::pos2(r.left() + 22.0, r.center().y), Vec2::splat(20.0));
                p.image(t.id(), ir, UV, tcol);
            }
            p.text(egui::pos2(r.left() + 38.0, r.center().y), egui::Align2::LEFT_CENTER, m.label(), egui::FontId::proportional(14.0), tcol);
            if resp.clicked() {
                sounds::play(Sound::Click);
                self.cfg.mode = m.key().to_string();
                let _ = self.cfg.save();
            }
        }
    }

    // ── Lewa strona: ostatnie wycinki ───────────────────────────────────────

    fn history_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ostatnie wycinki").size(19.0).strong().color(TEXT));
            ui.label(RichText::new(format!("{}", self.history.len())).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, "Otwórz folder", None, egui::vec2(120.0, 30.0), Kind::Ghost).clicked() {
                    crate::platform::open_folder(&self.cfg.save_dir());
                }
            });
        });
        ui.add_space(6.0);
        if self.history.is_empty() {
            let r = ui.available_rect_before_wrap();
            let p = ui.painter();
            let t = ease(self.opened.elapsed().as_secs_f32() / 0.6);
            if let Some(sc) = &self.scissors {
                let ir = Rect::from_center_size(r.center() - egui::vec2(0.0, 50.0 - 10.0 * (1.0 - t)), Vec2::splat(72.0));
                p.image(sc.id(), ir, UV, alpha(c(theme::accent_light()), 0.5 * t));
            }
            p.text(r.center() + egui::vec2(0.0, 20.0), egui::Align2::CENTER_CENTER, "Nie masz jeszcze żadnych wycinków", egui::FontId::proportional(18.0), alpha(TEXT, t));
            p.text(
                r.center() + egui::vec2(0.0, 46.0),
                egui::Align2::CENTER_CENTER,
                format!("Kliknij „Wytnij” albo naciśnij {}", self.hotkeys_text()),
                egui::FontId::proportional(14.0),
                alpha(MUTED, t),
            );
            if t < 1.0 {
                ctx.request_repaint();
            }
            return;
        }

        let pointer = ctx.pointer_hover_pos();
        let area_rect = ui.available_rect_before_wrap();
        let card = egui::vec2(206.0, 132.0);
        let gap = 14.0;
        let cols = ((area_rect.width() + gap) / (card.x + gap)).floor().max(1.0) as usize;
        let mut rects: Vec<Rect> = Vec::new();
        let mut action: Option<(usize, &'static str)> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let rows = self.history.len().div_ceil(cols);
            let (grid, _) = ui.allocate_exact_size(egui::vec2(area_rect.width(), rows as f32 * (card.y + 26.0 + gap)), Sense::hover());
            for (i, h) in self.history.iter().enumerate() {
                let (col, row) = (i % cols, i / cols);
                let r = Rect::from_min_size(grid.min + egui::vec2(col as f32 * (card.x + gap), row as f32 * (card.y + 26.0 + gap)), card);
                rects.push(r);
                let resp = ui.interact(r, Id::unique(("card", &h.path)), Sense::click());
                hover_sound(ui, &resp);
                let p = ui.painter();
                // Pojawianie się: kaskada przy otwarciu, „wpadanie” nowego wycinka.
                let now = Instant::now();
                let age = now.saturating_duration_since(h.born).as_secs_f32();
                let a = if now < h.born { 0.0 } else { ease(age / 0.4) };
                if a < 1.0 {
                    ctx.request_repaint();
                }
                let hov = ctx.animate_bool_with_time(resp.id, resp.hovered() || self.zoomed == Some(i), 0.15);
                let lift = hov * 3.0;
                let rr = Rect::from_center_size(r.center() - egui::vec2(0.0, lift + (1.0 - a) * 18.0), r.size() * (0.85 + 0.15 * a) * (1.0 + 0.03 * hov));
                glow(p, rr, 12.0, c(theme::accent_light()), hov * 1.1 * a);
                p.rect_filled(rr.translate(egui::vec2(0.0, 4.0)), 12.0, alpha(Color32::BLACK, 0.35 * a));
                p.rect_filled(rr, 12.0, alpha(mix(CARD, CARD_HI, hov), a));
                if let Some(t) = &h.tex {
                    let inner = rr.shrink(8.0);
                    let ts = t.resolution_vec2();
                    let k = (inner.width() / ts.x).min(inner.height() / ts.y);
                    let ir = Rect::from_center_size(inner.center(), ts * k);
                    p.add(egui::epaint::RectShape::filled(ir, 6.0, alpha(Color32::WHITE, a)).with_texture(t.id(), UV));
                } else {
                    p.text(rr.center(), egui::Align2::CENTER_CENTER, "…", egui::FontId::proportional(18.0), MUTED);
                }
                p.rect_stroke(rr, 12.0, Stroke::new(1.0 + hov, alpha(mix(LINE, c(theme::accent_light()), hov), a)), egui::StrokeKind::Inside);
                p.text(
                    egui::pos2(r.left() + 4.0, r.bottom() + 8.0),
                    egui::Align2::LEFT_TOP,
                    stamp_label(&h.path),
                    egui::FontId::proportional(12.5),
                    alpha(mix(MUTED, TEXT, hov), a),
                );
                if resp.double_clicked() {
                    action = Some((i, "open"));
                } else if resp.clicked() {
                    action = Some((i, "copy"));
                }
                resp.context_menu(|ui| {
                    for (label, act) in [("Kopiuj", "copy"), ("Otwórz", "open"), ("Zapisz jako…", "saveas"), ("Pokaż w folderze", "folder"), ("Usuń", "delete")] {
                        if ui.button(label).clicked() {
                            action = Some((i, act));
                            ui.close();
                        }
                    }
                });
            }
        });

        // Najechanie → po chwili powiększenie (z przyciskami).
        let clip = area_rect;
        let zoom_rect = |r: Rect| -> Rect {
            let big = Rect::from_center_size(r.center(), r.size() * 1.85);
            let dx = (clip.left() + 6.0 - big.left()).max(0.0) - (big.right() - clip.right() + 6.0).max(0.0);
            let dy = (clip.top() + 6.0 - big.top()).max(0.0) - (big.bottom() - clip.bottom() + 6.0).max(0.0);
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
            let z = ctx.animate_bool_with_time(Id::unique(("zoom", i)), self.zoomed == Some(i), 0.2);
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
                p.rect_filled(zrect.translate(egui::vec2(0.0, 10.0)).expand(4.0), 16.0, alpha(Color32::BLACK, 0.45 * z));
                glow(p, zrect, 14.0, c(theme::accent_light()), 1.4 * z);
                p.rect_filled(zrect, 14.0, CARD_HI);
                if let Some(t) = &tex {
                    let mut inner = zrect.shrink(10.0);
                    inner.max.y -= 38.0 * z;
                    let ts = t.resolution_vec2();
                    let k = (inner.width() / ts.x).min(inner.height() / ts.y);
                    let ir = Rect::from_center_size(inner.center(), ts * k);
                    p.add(egui::epaint::RectShape::filled(ir, 8.0, Color32::WHITE).with_texture(t.id(), UV));
                }
                p.rect_stroke(zrect, 14.0, Stroke::new(1.5, c(theme::accent_light())), egui::StrokeKind::Inside);
                if zresp.double_clicked() {
                    action = Some((i, "open"));
                } else if zresp.clicked() {
                    action = Some((i, "copy"));
                }
                if z > 0.6 {
                    let bar = Rect::from_min_max(egui::pos2(zrect.left() + 10.0, zrect.bottom() - 40.0), egui::pos2(zrect.right() - 10.0, zrect.bottom() - 8.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    child.set_opacity(((z - 0.6) / 0.4).clamp(0.0, 1.0));
                    child.spacing_mut().item_spacing.x = 6.0;
                    let w = (bar.width() - 3.0 * 6.0) / 4.0;
                    for (label, act, kind) in [("Kopiuj", "copy", Kind::Primary), ("Zapisz", "saveas", Kind::Normal), ("Otwórz", "open", Kind::Normal), ("Usuń", "delete", Kind::Danger)] {
                        if button(&mut child, label, None, egui::vec2(w, 30.0), kind).clicked() {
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
                    self.toast("Usunięto");
                }
                _ => {}
            }
        }
    }

    // ── Prawa strona: wszystkie ustawienia razem ────────────────────────────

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
                        self.toast("Dodaj Ctrl, Alt albo Shift");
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

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.label(RichText::new("Ustawienia").size(19.0).strong().color(TEXT));
        ui.label(RichText::new("Zmiany zapisują się same.").size(12.5).color(MUTED));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);

            // Skróty
            section(ui, "Skróty klawiszowe");
            while self.cfg.hotkeys.len() < 2 {
                self.cfg.hotkeys.push(String::new());
            }
            for (slot, label) in [(0usize, "Główny"), (1, "Zapasowy")] {
                ui.horizontal(|ui| {
                    ui.add_sized([70.0, 36.0], egui::Label::new(RichText::new(label).color(MUTED)));
                    let hk = self.cfg.hotkeys[slot].clone();
                    if keycaps(ui, &hk, self.binding == Some(slot)).on_hover_text("Kliknij i wciśnij nowy skrót").clicked() {
                        let next = if self.binding == Some(slot) { None } else { Some(slot) };
                        self.set_binding(next);
                    }
                    if button(ui, "PrtSc", None, egui::vec2(58.0, 30.0), Kind::Ghost).on_hover_text("Ustaw klawisz Print Screen").clicked() {
                        self.cfg.hotkeys[slot] = "PrintScreen".into();
                        self.set_binding(None);
                        self.save_now();
                    }
                    if button(ui, "Wyczyść", None, egui::vec2(70.0, 30.0), Kind::Ghost).clicked() {
                        self.cfg.hotkeys[slot].clear();
                        self.set_binding(None);
                        self.save_now();
                    }
                });
            }
            if ui.link(RichText::new("PrtSc nie działa? Wyłącz go w ustawieniach Windows").size(12.5)).clicked() {
                crate::platform::open_uri("ms-settings:easeofaccess-keyboard");
            }

            // Wyślij do
            section(ui, "Wyślij do");
            ui.label(RichText::new("SnapCiach wkleja wycinek do aplikacji — Enter naciskasz Ty.").size(12.5).color(MUTED));
            let mut remove = None;
            let mut swap = None;
            let mut changed = false;
            let n = self.apps.len();
            for i in 0..n {
                let expanded = self.expanded_app == Some(i);
                let frame = egui::Frame::new().fill(CARD_HI).corner_radius(10).inner_margin(egui::Margin::symmetric(8, 6)).stroke(Stroke::new(1.0, LINE));
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        if let Some(t) = self.app_icons.get(&self.apps[i].name) {
                            ui.painter().image(t.id(), ir, UV, Color32::WHITE);
                        } else {
                            let a = &self.apps[i];
                            ui.painter().circle_filled(ir.center(), 13.0, Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                            let letter: String = a.name.chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
                            ui.painter().text(ir.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(14.0), Color32::WHITE);
                        }
                        let name_edit = egui::TextEdit::singleline(&mut self.apps[i].name).frame(egui::Frame::NONE).desired_width(120.0);
                        if ui.add(name_edit).changed() {
                            changed = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, "Usuń", None, egui::vec2(52.0, 26.0), Kind::Ghost).clicked() {
                                remove = Some(i);
                            }
                            if button(ui, if expanded { "Zwiń" } else { "Więcej" }, None, egui::vec2(62.0, 26.0), Kind::Ghost).clicked() {
                                self.expanded_app = if expanded { None } else { Some(i) };
                            }
                            if i > 0 && button(ui, "Wyżej", None, egui::vec2(56.0, 26.0), Kind::Ghost).clicked() {
                                swap = Some((i - 1, i));
                            }
                        });
                    });
                    let open = ctx.animate_bool_with_time(Id::unique(("approw", i)), expanded, 0.18);
                    if open > 0.01 {
                        ui.set_opacity(open);
                        let a = &mut self.apps[i];
                        egui::Grid::new(("appgrid", i)).num_columns(2).spacing(egui::vec2(8.0, 6.0)).show(ui, |ui| {
                            ui.label(RichText::new("Kolor").color(MUTED));
                            if ui.color_edit_button_srgb(&mut a.color).changed() {
                                changed = true;
                            }
                            ui.end_row();
                            for (label, val, hint) in [
                                ("Program", &mut a.exe, "np. discord.exe"),
                                ("Tytuł karty", &mut a.title, "np. Discord"),
                                ("Gdy zamknięta", &mut a.open, "adres strony albo discord://"),
                            ] {
                                ui.label(RichText::new(label).color(MUTED));
                                if ui.add(egui::TextEdit::singleline(val).hint_text(hint).desired_width(f32::INFINITY)).changed() {
                                    changed = true;
                                }
                                ui.end_row();
                            }
                        });
                    }
                });
            }
            if let Some(i) = remove {
                self.apps.remove(i);
                self.expanded_app = None;
                changed = true;
            }
            if let Some((a, b)) = swap {
                self.apps.swap(a, b);
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                if button(ui, "+ Dodaj aplikację", None, egui::vec2(150.0, 32.0), Kind::Normal).clicked() {
                    self.apps.push(AppDraft { name: "Nowa aplikacja".into(), exe: String::new(), title: String::new(), open: String::new(), color: [0xC4, 0x2B, 0x4A] });
                    self.expanded_app = Some(self.apps.len() - 1);
                    changed = true;
                }
                if button(ui, "Odśwież ikonki", None, egui::vec2(124.0, 32.0), Kind::Ghost).clicked() {
                    let apps: Vec<AppTarget> = self.apps.iter().map(AppDraft::to_target).collect();
                    let tx = self.tx.clone();
                    let c2 = ctx.clone();
                    std::thread::spawn(move || {
                        icons::refresh(&apps, true);
                        let _ = tx.send(Msg::IconsReady);
                        c2.request_repaint();
                    });
                }
                if button(ui, "Domyślne", None, egui::vec2(90.0, 32.0), Kind::Ghost).clicked() {
                    self.apps = config::default_targets().iter().map(AppDraft::from).collect();
                    changed = true;
                }
            });
            if changed {
                self.mark_dirty();
            }

            // Zapis i schowek
            section(ui, "Zapis i schowek");
            if toggle(ui, &mut self.cfg.auto_copy, "Kopiuj od razu po zaznaczeniu") {
                self.mark_dirty();
            }
            if toggle(ui, &mut self.cfg.auto_save, "Zapisuj każdy wycinek do folderu") {
                self.mark_dirty();
            }
            ui.horizontal(|ui| {
                let default = self.cfg.save_dir();
                let r = ui.add(egui::TextEdit::singleline(&mut self.cfg.save_dir).hint_text(default.display().to_string()).desired_width(ui.available_width() - 100.0));
                if r.changed() {
                    self.mark_dirty();
                }
                if button(ui, "Wybierz…", None, egui::vec2(88.0, 30.0), Kind::Normal).clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(&default).pick_folder() {
                        self.cfg.save_dir = p.display().to_string();
                        self.mark_dirty();
                    }
                }
            });

            // Wygląd i dźwięki
            section(ui, "Wygląd i dźwięki");
            if toggle(ui, &mut self.cfg.sounds, "Dźwięki (najechanie, klik, „ciach”)") {
                sounds::set_enabled(self.cfg.sounds);
                if self.cfg.sounds {
                    sounds::play(Sound::Snip);
                }
                self.mark_dirty();
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for t in theme::THEMES {
                    let selected = self.cfg.theme == t.0;
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(126.0, 34.0), Sense::click());
                    hover_sound(ui, &resp);
                    let h = ctx.animate_bool_with_time(resp.id, resp.hovered() || selected, 0.15);
                    let p = ui.painter();
                    glow(p, rect, 9.0, c(t.3), h * 0.8);
                    p.rect_filled(rect, 9.0, mix(CARD_HI, c(theme::HOVER), h));
                    p.rect_stroke(rect, 9.0, Stroke::new(1.0 + h, mix(LINE, c(t.3), h)), egui::StrokeKind::Inside);
                    p.circle_filled(rect.left_center() + egui::vec2(15.0, 0.0), 6.5, c(t.2));
                    p.circle_filled(rect.left_center() + egui::vec2(26.0, 0.0), 6.5, c(t.4));
                    p.text(rect.left_center() + egui::vec2(38.0, 0.0), egui::Align2::LEFT_CENTER, t.1, egui::FontId::proportional(13.5), TEXT);
                    if resp.clicked() {
                        sounds::play(Sound::Click);
                        self.cfg.theme = t.0.to_string();
                        theme::set_theme(t.0);
                        apply_style(&ctx);
                        self.mark_dirty();
                    }
                }
            });

            // Ogólne
            section(ui, "Ogólne");
            let mut auto = self.autostart;
            if toggle(ui, &mut auto, "Uruchamiaj razem z Windows") {
                match winutil::set_autostart(auto) {
                    Ok(()) => self.autostart = auto,
                    Err(e) => self.toast(format!("Nie udało się: {e}")),
                }
            }
            if toggle(ui, &mut self.cfg.auto_update, "Ciche aktualizacje") {
                self.mark_dirty();
            }
            ui.label(RichText::new("Ręczne sprawdzanie: na dole okna.").size(12.5).color(MUTED));
            ui.horizontal(|ui| {
                if button(ui, "Wyczyść historię", None, egui::vec2(140.0, 32.0), Kind::Ghost).clicked() {
                    let _ = std::fs::remove_dir_all(config::history_dir());
                    self.history.clear();
                    self.toast("Historia wyczyszczona");
                }
                if button(ui, "Zamknij całkowicie", None, egui::vec2(150.0, 32.0), Kind::Danger).on_hover_text("Wyłącza też skróty i ikonę przy zegarze").clicked() {
                    let _ = ipc::send("quit", Duration::from_secs(2));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.add_space(16.0);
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
                        self.toast(format!("Nie udało się wyciąć: {e}"));
                    } else if r == "busy" {
                        self.toast("Wycinanie już trwa");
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
}

impl eframe::App for WinApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_msgs(ctx);
        self.scan_history(ctx);
        self.capture_binding(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let win_w = ctx.content_rect().width();
        egui::Panel::top("gora")
            .frame(egui::Frame::new().fill(WIN_BG).inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 10 }))
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("dol").frame(egui::Frame::new().fill(Color32::from_rgb(0x0E, 0x06, 0x14)).inner_margin(egui::Margin::symmetric(18, 9)).stroke(Stroke::new(1.0, LINE))).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, text) = match self.agent_ok {
                    Some(true) => (Color32::from_rgb(0x2F, 0xBF, 0x71), "Działa w tle — skróty aktywne"),
                    Some(false) => (Color32::from_rgb(0xE0, 0x28, 0x3E), "Program w tle nie odpowiada"),
                    None => (Color32::GRAY, "Uruchamiam…"),
                };
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                let pulse = 0.6 + 0.4 * ((ctx.input(|i| i.time) as f32) * 2.0).sin().abs();
                ui.painter().circle_filled(r.center(), 6.0, alpha(dot, 0.25 * pulse));
                ui.painter().circle_filled(r.center(), 4.0, dot);
                ui.label(RichText::new(text).size(12.5).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.update_bar(ui);
                    ui.add_space(14.0);
                    if let Some((msg, t)) = &self.toast {
                        let age = t.elapsed().as_secs_f32();
                        if age < 3.5 {
                            let a = ease(age / 0.25).min(((3.5 - age) / 0.5).clamp(0.0, 1.0));
                            let g = ui.painter().layout_no_wrap(msg.clone(), egui::FontId::proportional(13.5), Color32::WHITE);
                            let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(28.0, 10.0), Sense::hover());
                            let r = r.translate(egui::vec2(0.0, (1.0 - a) * 8.0));
                            ui.painter().rect_filled(r, 10.0, alpha(c(theme::accent()), a));
                            ui.painter().galley(r.center() - g.size() / 2.0, g, alpha(Color32::WHITE, a));
                            ctx.request_repaint_after(Duration::from_millis(30));
                        }
                    }
                });
            });
        });
        let right_w = (win_w * 0.42).clamp(380.0, 480.0);
        egui::Panel::right("ustawienia")
            .resizable(false)
            .exact_size(right_w)
            .frame(egui::Frame::new().fill(CARD).inner_margin(egui::Margin { left: 18, right: 10, top: 14, bottom: 6 }).stroke(Stroke::new(1.0, LINE)))
            .show(ui, |ui| self.settings_view(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(WIN_BG).inner_margin(egui::Margin { left: 18, right: 16, top: 14, bottom: 8 })).show(ui, |ui| {
            self.history_view(ui);
        });
        ctx.request_repaint_after(Duration::from_millis(if self.agent_ok == Some(true) { 250 } else { 500 }));
    }
}

/// Uruchamia okno (albo przywraca już otwarte).
pub fn run(restart: bool) {
    // Po aktualizacji („--restart”) czekamy, aż stare okno się zamknie.
    let Some(_instance) = update::SingleInstance::acquire("SnapCiach-okno", restart) else {
        winutil::focus_window(WINDOW_TITLE);
        return;
    };
    let icon = egui::IconData { rgba: crate::platform::app_icon_rgba(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([1180.0, 700.0])
            .with_min_inner_size([980.0, 540.0])
            .with_icon(icon),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(WINDOW_TITLE, options, Box::new(|cc| Ok(Box::new(WinApp::new(cc))))) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("SnapCiach")
            .set_description(format!("Nie udało się otworzyć okna: {e}\n\nSkróty dalej działają w tle."))
            .show();
    }
}

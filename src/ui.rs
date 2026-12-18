//! Główne okno SnapCiach (jak Narzędzie Wycinanie): Wytnij, tryby, historia, ustawienia.
//! Okno to osobny proces; wycinaniem zajmuje się program w tle (agent) — rozmawiają przez ipc.rs.
//! Zamknięcie okna (X) zostawia SnapCiach w zasobniku — skróty dalej działają.

use crate::config::{self, AppTarget, Config};
use crate::modebar::{mode_icon, SnipMode};
use crate::theme::{self, Rgb};
use crate::{ipc, update, winutil};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, RichText, Stroke, TextureHandle};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "SnapCiach";

enum Msg {
    SnipDone(String),
    Toast(String),
    Thumb(PathBuf, ColorImage),
    Agent(bool),
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum View {
    Main,
    Settings,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Shortcuts,
    Apps,
    Saving,
    General,
}

/// Aplikacja w edycji (pola tekstowe trzymane osobno, żeby wygodnie pisać przecinki).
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
}

struct WinApp {
    cfg: Config,
    draft: Config,
    apps: Vec<AppDraft>,
    view: View,
    tab: Tab,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    history: Vec<HistItem>,
    last_scan: Option<Instant>,
    toast: Option<(String, Instant)>,
    snipping: bool,
    binding: Option<usize>,
    autostart: bool,
    agent_ok: Option<bool>,
    icons: Vec<(SnipMode, TextureHandle)>,
    logo: Option<TextureHandle>,
    scissors: Option<TextureHandle>,
}

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

/// Wygląd okna: ciemny fiolet + akcent z motywu.
fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let bg = c(theme::BG);
    let border = c(theme::BG_BORDER);
    let hover = c(theme::HOVER);
    let accent = c(theme::accent());
    let light = c(theme::accent_light());
    v.panel_fill = bg;
    v.window_fill = Color32::from_rgb(0x22, 0x12, 0x30);
    v.extreme_bg_color = Color32::from_rgb(0x12, 0x09, 0x1A);
    v.faint_bg_color = Color32::from_rgb(0x24, 0x13, 0x33);
    v.hyperlink_color = light;
    v.selection.bg_fill = accent;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(c(theme::ICON));
    let r = CornerRadius::same(8);
    v.widgets.noninteractive.bg_fill = bg;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x2A, 0x16, 0x3B);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2A, 0x16, 0x3B);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, light);
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = accent;
    v.widgets.active.bg_stroke = Stroke::new(1.0, light);
    v.widgets.active.corner_radius = r;
    v.widgets.open.bg_fill = hover;
    v.widgets.open.weak_bg_fill = hover;
    v.widgets.open.corner_radius = r;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
    });
}

/// Segoe UI z Windows (jeśli jest), domyślna czcionka egui jako zapas.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [("segoe", "C:\\Windows\\Fonts\\segoeui.ttf"), ("segoe-sb", "C:\\Windows\\Fonts\\seguisb.ttf")] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        }
    }
    if fonts.font_data.contains_key("segoe") {
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "segoe".into());
        }
    }
    ctx.set_fonts(fonts);
}

fn icon_texture(ctx: &egui::Context, name: &str, draw: impl FnOnce(&mut tiny_skia::Pixmap)) -> Option<TextureHandle> {
    let mut pm = tiny_skia::Pixmap::new(48, 48)?;
    draw(&mut pm);
    let rgba = pm.take_demultiplied();
    let img = ColorImage::from_rgba_unmultiplied([48, 48], &rgba);
    Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR))
}

/// Nożyczki do przycisku „Wytnij”.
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

/// "SnapCiach_2026-12-18_21-05-00_000.png" → "18.12  21:05".
fn stamp_label(p: &std::path::Path) -> String {
    let name = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let parts: Vec<&str> = name.split('_').collect();
    if parts.len() >= 3 {
        let d: Vec<&str> = parts[1].split('-').collect();
        let t: Vec<&str> = parts[2].split('-').collect();
        if d.len() == 3 && t.len() >= 2 {
            return format!("{}.{}  {}:{}", d[2], d[1], t[0], t[1]);
        }
    }
    name
}

/// "alt+shift+KeyS" → "Alt + Shift + S".
pub fn pretty_hotkey(s: &str) -> String {
    if s.trim().is_empty() {
        return "— brak —".into();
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

/// Klawisz egui → nazwa dla global-hotkey (None = nieobsługiwany).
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
        load_fonts(ctx);
        apply_style(ctx);
        let (tx, rx) = channel();

        // Program w tle (skróty, nakładka) — uruchom, jeśli nie działa.
        let t = tx.clone();
        let c2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = t.send(Msg::Agent(ipc::ensure_agent()));
            c2.request_repaint();
        });

        let icons = SnipMode::ALL
            .iter()
            .filter_map(|&m| icon_texture(ctx, m.key(), |pm| mode_icon(pm, m, 24.0, 24.0, 1.6)).map(|t| (m, t)))
            .collect();
        let logo = {
            let rgba = crate::platform::app_icon_rgba(64);
            Some(ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([64, 64], &rgba), egui::TextureOptions::LINEAR))
        };
        let scissors = icon_texture(ctx, "nozyczki", draw_scissors);
        // Podgląd do testów: SNAPCIACH_VIEW=settings / apps / general.
        let dbg = std::env::var("SNAPCIACH_VIEW").unwrap_or_default();
        let view = if dbg.is_empty() { View::Main } else { View::Settings };
        let tab = match dbg.as_str() {
            "apps" => Tab::Apps,
            "general" => Tab::General,
            "saving" => Tab::Saving,
            _ => Tab::Shortcuts,
        };
        Self {
            apps: cfg.apps.iter().map(AppDraft::from).collect(),
            draft: cfg.clone(),
            cfg,
            view,
            tab,
            tx,
            rx,
            history: Vec::new(),
            last_scan: None,
            toast: None,
            snipping: false,
            binding: None,
            autostart: winutil::is_autostart(),
            agent_ok: None,
            icons,
            logo,
            scissors,
        }
    }

    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    fn mode(&self) -> SnipMode {
        SnipMode::from_key(&self.cfg.mode)
    }

    fn icon(&self, m: SnipMode) -> Option<&TextureHandle> {
        self.icons.iter().find(|(k, _)| *k == m).map(|(_, t)| t)
    }

    // ── Wycinanie ───────────────────────────────────────────────────────────

    fn snip(&mut self, ctx: &egui::Context) {
        if self.snipping {
            return;
        }
        self.snipping = true;
        let _ = self.cfg.save();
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
        if self.last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.last_scan = Some(Instant::now());
        let mut files: Vec<PathBuf> = std::fs::read_dir(config::history_dir())
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        files.reverse(); // najnowsze pierwsze
        if files.len() == self.history.len() && files.iter().zip(&self.history).all(|(a, b)| *a == b.path) {
            return;
        }
        let mut old: Vec<HistItem> = std::mem::take(&mut self.history);
        for p in files {
            if let Some(i) = old.iter().position(|h| h.path == p) {
                self.history.push(old.swap_remove(i));
            } else {
                self.history.push(HistItem { path: p, tex: None, loading: false });
            }
        }
        // Miniatury ładujemy w tle.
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
                        let t = image::imageops::thumbnail(&img.to_rgba8(), 320.min(img.width()), {
                            let w = 320.min(img.width()) as f32;
                            ((img.height() as f32 * w / img.width().max(1) as f32).round() as u32).max(1)
                        });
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
            Ok(()) => self.toast("Skopiowano do schowka"),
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

    // ── Ekran główny ────────────────────────────────────────────────────────

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(28.0, 28.0)));
            }
            ui.label(RichText::new("SnapCiach").size(19.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if self.view == View::Settings { "Wróć" } else { "Ustawienia" };
                if ui.button(label).clicked() {
                    self.binding = None;
                    if self.view == View::Settings {
                        self.view = View::Main;
                    } else {
                        self.draft = self.cfg.clone();
                        self.apps = self.cfg.apps.iter().map(AppDraft::from).collect();
                        self.autostart = winutil::is_autostart();
                        self.view = View::Settings;
                    }
                }
            });
        });
        ui.add_space(4.0);
        if self.view == View::Settings {
            return;
        }
        ui.horizontal(|ui| {
            let label = RichText::new("Wytnij").size(17.0).strong().color(Color32::WHITE);
            let snip = match &self.scissors {
                Some(t) => egui::Button::image_and_text(egui::Image::new(t).fit_to_exact_size(egui::vec2(22.0, 22.0)), label),
                None => egui::Button::new(label),
            }
            .fill(c(theme::accent()))
            .min_size(egui::vec2(140.0, 40.0));
            if ui.add_enabled(!self.snipping, snip).on_hover_text(format!("Skrót: {}", self.hotkeys_text())).clicked() {
                self.snip(&ctx);
            }
            ui.add_space(6.0);
            // Tryby jak w Wycinaniu.
            let current = self.mode();
            for m in SnipMode::ALL {
                let selected = m == current;
                let mut btn = if let Some(t) = self.icon(m) {
                    egui::Button::image_and_text(egui::Image::new(t).fit_to_exact_size(egui::vec2(20.0, 20.0)), m.label())
                } else {
                    egui::Button::new(m.label())
                };
                btn = btn.selected(selected).min_size(egui::vec2(0.0, 40.0));
                if ui.add(btn).on_hover_text(m.hint()).clicked() {
                    self.cfg.mode = m.key().to_string();
                    let _ = self.cfg.save();
                }
            }
        });
        ui.add_space(6.0);
    }

    fn hotkeys_text(&self) -> String {
        let list: Vec<String> = self.cfg.hotkeys.iter().filter(|h| !h.trim().is_empty()).map(|h| pretty_hotkey(h)).collect();
        if list.is_empty() { "brak".into() } else { list.join("  lub  ") }
    }

    fn main_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Ostatnie wycinki");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Otwórz folder").clicked() {
                    crate::platform::open_folder(&self.cfg.save_dir());
                }
                ui.weak(format!("Skrót: {}", self.hotkeys_text()));
            });
        });
        ui.add_space(4.0);
        if self.history.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Nie masz jeszcze żadnych wycinków").size(17.0));
                ui.weak(format!("Kliknij „Wytnij” albo naciśnij {}", self.hotkeys_text()));
            });
            return;
        }
        let mut action: Option<(usize, &'static str)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let card_w = 168.0;
            let gap = 12.0;
            let cols = ((ui.available_width() + gap) / (card_w + gap)).floor().max(1.0) as usize;
            egui::Grid::new("historia").spacing(egui::vec2(gap, gap)).show(ui, |ui| {
                for (i, h) in self.history.iter().enumerate() {
                    let size = egui::vec2(card_w, 104.0);
                    let inner = size - egui::vec2(16.0, 12.0);
                    let resp = ui
                        .vertical(|ui| {
                            ui.set_width(card_w);
                            let r = if let Some(t) = &h.tex {
                                let ts = t.resolution_vec2();
                                let k = (inner.x / ts.x).min(inner.y / ts.y);
                                let img = egui::Image::new(t).fit_to_exact_size(ts * k).corner_radius(6);
                                ui.add_sized(size, egui::Button::image(img).frame(true))
                            } else {
                                ui.add_sized(size, egui::Button::new(RichText::new("…").weak()))
                            };
                            ui.small(RichText::new(stamp_label(&h.path)).weak());
                            r
                        })
                        .inner;
                    let resp = resp.on_hover_text("Klik: kopiuj  ·  podwójny klik: otwórz  ·  prawy: więcej");
                    if resp.double_clicked() {
                        action = Some((i, "open"));
                    } else if resp.clicked() {
                        action = Some((i, "copy"));
                    }
                    resp.context_menu(|ui| {
                        for (label, a) in [
                            ("Kopiuj", "copy"),
                            ("Otwórz", "open"),
                            ("Zapisz jako…", "saveas"),
                            ("Pokaż w folderze", "folder"),
                            ("Usuń", "delete"),
                        ] {
                            if ui.button(label).clicked() {
                                action = Some((i, a));
                                ui.close();
                            }
                        }
                    });
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some((i, a)) = action {
            let p = self.history[i].path.clone();
            match a {
                "copy" => self.copy_file(&p),
                "open" => crate::platform::open_file_default(&p),
                "saveas" => self.save_as(&p),
                "folder" => crate::platform::show_in_folder(&p),
                "delete" => {
                    let _ = std::fs::remove_file(&p);
                    self.history.remove(i);
                    self.toast("Usunięto");
                }
                _ => {}
            }
        }
    }

    // ── Ustawienia ──────────────────────────────────────────────────────────

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (t, label) in [(Tab::Shortcuts, "Skróty"), (Tab::Apps, "Wyślij do"), (Tab::Saving, "Zapis i schowek"), (Tab::General, "Ogólne")] {
                if ui.selectable_label(self.tab == t, label).clicked() {
                    self.tab = t;
                    self.set_binding(None);
                }
            }
        });
        ui.separator();
        let bottom = 52.0;
        egui::ScrollArea::vertical().max_height((ui.available_height() - bottom).max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
            match self.tab {
                Tab::Shortcuts => self.tab_shortcuts(ui),
                Tab::Apps => self.tab_apps(ui),
                Tab::Saving => self.tab_saving(ui),
                Tab::General => self.tab_general(ui),
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let save = egui::Button::new(RichText::new("Zapisz").strong().color(Color32::WHITE)).fill(c(theme::accent())).min_size(egui::vec2(110.0, 34.0));
            if ui.add(save).clicked() {
                self.save_settings();
            }
            if ui.add(egui::Button::new("Anuluj").min_size(egui::vec2(90.0, 34.0))).clicked() {
                self.set_binding(None);
                self.draft = self.cfg.clone();
                self.apps = self.cfg.apps.iter().map(AppDraft::from).collect();
                theme::set_theme(&self.cfg.theme);
                apply_style(ui.ctx());
                self.view = View::Main;
            }
        });
    }

    fn set_binding(&mut self, slot: Option<usize>) {
        if self.binding.is_some() != slot.is_some() {
            // Na czas wpisywania skrótu wyłącz skróty w tle, żeby nie odpalały wycinania.
            let cmd = if slot.is_some() { "hotkeys off" } else { "hotkeys on" };
            std::thread::spawn(move || {
                let _ = ipc::send(cmd, Duration::from_secs(2));
            });
        }
        self.binding = slot;
    }

    fn tab_shortcuts(&mut self, ui: &mut egui::Ui) {
        ui.label("Skrót uruchamia wycinanie w ostatnio wybranym trybie.");
        ui.add_space(6.0);
        while self.draft.hotkeys.len() < 2 {
            self.draft.hotkeys.push(String::new());
        }
        // Przechwyć naciśnięcie klawiszy.
        if let Some(slot) = self.binding {
            let events = ui.ctx().input(|i| i.events.clone());
            for ev in events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                    if key == egui::Key::Escape {
                        self.set_binding(None);
                        break;
                    }
                    if let Some(tok) = key_token(key) {
                        let is_f = tok.starts_with('F') && tok.len() <= 3;
                        if !(modifiers.ctrl || modifiers.alt || modifiers.shift || is_f) {
                            self.toast("Dodaj Ctrl, Alt albo Shift (same litery zajęłyby klawiaturę)");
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
                        self.draft.hotkeys[slot] = parts.join("+");
                        self.set_binding(None);
                        break;
                    }
                }
            }
        }
        egui::Grid::new("skroty").num_columns(2).spacing(egui::vec2(12.0, 10.0)).show(ui, |ui| {
            for (slot, label) in [(0usize, "Główny skrót"), (1, "Zapasowy skrót")] {
                ui.label(label);
                ui.horizontal(|ui| {
                    let waiting = self.binding == Some(slot);
                    let text = if waiting { "Naciśnij skrót…  (Esc = anuluj)".to_string() } else { pretty_hotkey(&self.draft.hotkeys[slot]) };
                    let b = egui::Button::new(RichText::new(text).strong()).min_size(egui::vec2(220.0, 32.0)).selected(waiting);
                    if ui.add(b).on_hover_text("Kliknij i wciśnij nowy skrót").clicked() {
                        self.set_binding(if waiting { None } else { Some(slot) });
                    }
                    if ui.small_button("PrtSc").on_hover_text("Ustaw klawisz Print Screen").clicked() {
                        self.draft.hotkeys[slot] = "PrintScreen".into();
                        self.set_binding(None);
                    }
                    if ui.small_button("Wyczyść").clicked() {
                        self.draft.hotkeys[slot].clear();
                        self.set_binding(None);
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(10.0);
        ui.weak("PrtSc nie działa? Windows 11 może go przejmować dla swojego wycinania.");
        if ui.link("Otwórz ustawienia klawiatury Windows i wyłącz „Użyj klawisza Print Screen…”").clicked() {
            crate::platform::open_uri("ms-settings:easeofaccess-keyboard");
        }
    }

    fn tab_apps(&mut self, ui: &mut egui::Ui) {
        ui.label("Aplikacje w panelu „Wyślij do”. SnapCiach przełącza na nie i wkleja wycinek — Enter naciskasz Ty.");
        ui.add_space(6.0);
        let mut remove = None;
        let mut swap = None;
        let n = self.apps.len();
        for (i, a) in self.apps.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).corner_radius(10).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut a.color);
                    ui.add(egui::TextEdit::singleline(&mut a.name).hint_text("Nazwa").desired_width(160.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Usuń").clicked() {
                            remove = Some(i);
                        }
                        if i + 1 < n && ui.small_button("Niżej").clicked() {
                            swap = Some((i, i + 1));
                        }
                        if i > 0 && ui.small_button("Wyżej").clicked() {
                            swap = Some((i - 1, i));
                        }
                    });
                });
                egui::CollapsingHeader::new("Szczegóły").id_salt(("app", i)).show(ui, |ui| {
                    egui::Grid::new(("appgrid", i)).num_columns(2).show(ui, |ui| {
                        ui.label("Program (.exe)");
                        ui.add(egui::TextEdit::singleline(&mut a.exe).hint_text("np. discord.exe").desired_width(260.0));
                        ui.end_row();
                        ui.label("Tytuł karty");
                        ui.add(egui::TextEdit::singleline(&mut a.title).hint_text("np. Discord").desired_width(260.0));
                        ui.end_row();
                        ui.label("Otwórz, gdy zamknięta");
                        ui.add(egui::TextEdit::singleline(&mut a.open).hint_text("adres strony albo np. discord://").desired_width(260.0));
                        ui.end_row();
                    });
                    ui.weak("Kilka wartości oddziel przecinkami.");
                });
            });
        }
        if let Some(i) = remove {
            self.apps.remove(i);
        }
        if let Some((a, b)) = swap {
            self.apps.swap(a, b);
        }
        ui.horizontal(|ui| {
            if ui.button("+ Dodaj aplikację").clicked() {
                self.apps.push(AppDraft { name: "Nowa aplikacja".into(), exe: String::new(), title: String::new(), open: String::new(), color: [0xC4, 0x2B, 0x4A] });
            }
            if ui.button("Przywróć domyślne").clicked() {
                self.apps = config::default_targets().iter().map(AppDraft::from).collect();
            }
        });
    }

    fn tab_saving(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.draft.auto_copy, "Kopiuj do schowka od razu po zaznaczeniu");
        ui.checkbox(&mut self.draft.auto_save, "Zapisuj każdy wycinek automatycznie do folderu");
        ui.add_space(8.0);
        ui.label("Folder na wycinki");
        ui.horizontal(|ui| {
            let default = self.draft.save_dir();
            ui.add(egui::TextEdit::singleline(&mut self.draft.save_dir).hint_text(default.display().to_string()).desired_width(300.0));
            if ui.button("Wybierz…").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_directory(&default).pick_folder() {
                    self.draft.save_dir = p.display().to_string();
                }
            }
            if ui.button("Otwórz").clicked() {
                crate::platform::open_folder(&self.draft.save_dir());
            }
        });
        ui.weak("Puste pole = Obrazy\\SnapCiach");
        ui.add_space(8.0);
        ui.label(format!("Historia w oknie: ostatnie {} wycinków.", config::HISTORY_LIMIT));
        if ui.button("Wyczyść historię").clicked() {
            let _ = std::fs::remove_dir_all(config::history_dir());
            self.history.clear();
            self.toast("Historia wyczyszczona");
        }
    }

    fn tab_general(&mut self, ui: &mut egui::Ui) {
        if ui.checkbox(&mut self.autostart, "Uruchamiaj SnapCiach razem z Windows").changed() {
            if let Err(e) = winutil::set_autostart(self.autostart) {
                self.toast(format!("Nie udało się: {e}"));
                self.autostart = winutil::is_autostart();
            }
        }
        ui.checkbox(&mut self.draft.auto_update, "Ciche aktualizacje (sprawdza co 6 godzin)");
        ui.horizontal(|ui| {
            if ui.button("Sprawdź aktualizacje teraz").clicked() {
                let tx = self.tx.clone();
                let c2 = ui.ctx().clone();
                self.toast("Sprawdzam…");
                std::thread::spawn(move || {
                    let r = ipc::send("update", Duration::from_secs(180)).unwrap_or_else(|e| format!("err {e}"));
                    let msg = if r == "latest" {
                        "Masz najnowszą wersję".to_string()
                    } else if let Some(v) = r.strip_prefix("new ") {
                        format!("Pobrano {v} — SnapCiach uruchomi się ponownie w tle")
                    } else {
                        format!("Aktualizacja: {}", r.trim_start_matches("err "))
                    };
                    let _ = tx.send(Msg::Toast(msg));
                    c2.request_repaint();
                });
            }
            ui.weak(format!("Wersja {}", update::VERSION));
        });
        ui.add_space(10.0);
        ui.label("Kolory");
        ui.horizontal_wrapped(|ui| {
            for t in theme::THEMES {
                let selected = self.draft.theme == t.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(132.0, 34.0), egui::Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 8, if selected { c(theme::HOVER) } else { Color32::from_rgb(0x2A, 0x16, 0x3B) });
                if selected || resp.hovered() {
                    p.rect_stroke(rect, 8, Stroke::new(1.5, c(t.3)), egui::StrokeKind::Inside);
                }
                p.circle_filled(rect.left_center() + egui::vec2(16.0, 0.0), 7.0, c(t.2));
                p.circle_filled(rect.left_center() + egui::vec2(28.0, 0.0), 7.0, c(t.4));
                p.text(rect.left_center() + egui::vec2(42.0, 0.0), egui::Align2::LEFT_CENTER, t.1, egui::FontId::proportional(14.0), c(theme::ICON));
                if resp.clicked() {
                    self.draft.theme = t.0.to_string();
                    theme::set_theme(t.0);
                    apply_style(ui.ctx());
                }
            }
        });
        ui.add_space(14.0);
        ui.separator();
        if ui.button("Zamknij SnapCiach całkowicie").on_hover_text("Wyłącza też skróty i ikonę przy zegarze").clicked() {
            let _ = ipc::send("quit", Duration::from_secs(2));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn save_settings(&mut self) {
        self.set_binding(None);
        self.draft.apps = self.apps.iter().map(AppDraft::to_target).filter(|a| !a.name.is_empty()).collect();
        self.draft.hotkeys.retain(|h| !h.trim().is_empty());
        if self.draft.hotkeys.is_empty() {
            self.draft.hotkeys = config::default_hotkeys();
        }
        self.draft.mode = self.cfg.mode.clone();
        if let Err(e) = self.draft.save() {
            self.toast(format!("Nie udało się zapisać: {e}"));
            return;
        }
        self.cfg = self.draft.clone();
        self.apps = self.cfg.apps.iter().map(AppDraft::from).collect();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let msg = match ipc::send("reload", Duration::from_secs(5)) {
                Ok(r) if r == "ok" => "Zapisano ustawienia".to_string(),
                Ok(r) => format!("Zapisano, ale skrót nie działa: {}", r.trim_start_matches("err ")),
                Err(_) => "Zapisano (program w tle zastosuje je po uruchomieniu)".to_string(),
            };
            let _ = tx.send(Msg::Toast(msg));
        });
        self.view = View::Main;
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
            }
        }
    }
}

impl eframe::App for WinApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_msgs(ctx);
        self.scan_history(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("gora").frame(egui::Frame::new().fill(c(theme::BG)).inner_margin(egui::Margin::symmetric(14, 6))).show(ui, |ui| {
            self.top_bar(ui);
        });
        egui::Panel::bottom("dol").frame(egui::Frame::new().fill(Color32::from_rgb(0x14, 0x0A, 0x1C)).inner_margin(egui::Margin::symmetric(14, 6))).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, text) = match self.agent_ok {
                    Some(true) => (Color32::from_rgb(0x2F, 0xBF, 0x71), "Działa w tle — skróty aktywne"),
                    Some(false) => (Color32::from_rgb(0xE0, 0x28, 0x3E), "Program w tle nie odpowiada"),
                    None => (Color32::GRAY, "Uruchamiam…"),
                };
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, dot);
                ui.small(text);
                if let Some((msg, t)) = &self.toast {
                    let age = t.elapsed().as_secs_f32();
                    if age < 4.0 {
                        let a = ((4.0 - age).min(1.0) * 255.0) as u8;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(msg.as_str()).color(Color32::from_rgba_unmultiplied(0xF3, 0xE9, 0xFF, a)).strong());
                        });
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(0x16, 0x0B, 0x20)).inner_margin(egui::Margin::same(14))).show(ui, |ui| {
            match self.view {
                View::Main => self.main_view(ui),
                View::Settings => self.settings_view(ui),
            }
        });
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

/// Uruchamia okno (albo przywraca już otwarte).
pub fn run() {
    let Some(_instance) = update::SingleInstance::acquire("SnapCiach-okno", false) else {
        winutil::focus_window(WINDOW_TITLE);
        return;
    };
    let icon = egui::IconData { rgba: crate::platform::app_icon_rgba(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([700.0, 520.0])
            .with_min_inner_size([560.0, 380.0])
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

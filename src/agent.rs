// SnapCiach — program w tle (agent): skróty, nakładka do wycinania, rysowanie, zasobnik.
//
// Działa w tle (ikona obok zegara). Skrót: PrtSc albo Alt+Shift+S (do zmiany w Ustawieniach).
// Tryby: prostokąt, okno, cały ekran, odręczny (pasek u góry nakładki).
//   • przeciągnij myszką, żeby zaznaczyć obszar (klik = cały monitor),
//   • rysuj na wycinku: pisak, zakreślacz, linia, strzałka, prostokąt, elipsa,
//   • od razu po zaznaczeniu wycinek jest w schowku (i po każdym rysunku),
//   • panel obok: Kopiuj, Zapisz, Zapisz jako, Wyślij do (Claude, ChatGPT, Discord…),
//   • Enter / ✓ — kopiuje i zapisuje PNG w Obrazy\SnapCiach.
//
// Klawisze w edycji:
//   P pisak · M zakreślacz · L linia · A strzałka · R prostokąt · E elipsa
//   1–7 kolor · kółko myszy = grubość · Shift = proste kąty / kwadrat / koło
//   Ctrl+Z cofnij · Ctrl+C kopiuj · Ctrl+S zapisz · Ctrl+Shift+S zapisz jako
//   Esc / prawy przycisk = zamknij (wycinek zostaje w schowku)

use crate::i18n::{t, tf};
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::rc::Rc;
use std::time::{Duration, Instant};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use image::RgbaImage;
use softbuffer::{Context, Surface};
use tiny_skia::{IntSize, Pixmap};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorIcon, Window, WindowAttributes, WindowId, WindowLevel};

use crate::config::{self, Config};
use crate::gfx::{self, pill, Frame, Text};
use crate::jobs::{Job, Jobs, Save};
use crate::modebar::{BarBtn, ModeBar, SnipMode};
use crate::panel::{Panel, PanelBtn};
use crate::platform::{self, MonitorRect, TrayAction};
use crate::shapes::{Shape, Tool};
use crate::theme::*;
use crate::toolbar::{Btn, Toolbar};
use crate::sounds::{self, Sound};
use crate::{ipc, update, winutil};

#[derive(Debug, Clone)]
enum UserEvent {
    Hotkey,
    Tray(TrayAction),
    /// Nowa wersja pobrana — uruchomimy ją, gdy nakładka będzie schowana.
    UpdateReady(String),
    /// Polecenie z okna SnapCiach (np. "snip rect", "reload").
    Ipc(String, Sender<String>),
    /// Wycinek zamówiony z okna (po chwili, żeby okno zdążyło się schować).
    SnipNow,
}

/// Co zrobić z gotowym wycinkiem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Copy,
    Save,
    SaveAs,
    Send(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hidden,
    Select,
    Edit,
    Outro,
}

/// Zrzut pulpitu + gotowe bufory pikseli.
struct Shot {
    image: RgbaImage,
    bright: Vec<u32>,
    dim: Vec<u32>,
    w: i32,
    h: i32,
    origin: (i32, i32),
    monitors: Vec<MonitorRect>,
}

impl Shot {
    fn take() -> Result<Self, String> {
        let cap = platform::capture()?;
        let (w, h) = (cap.image.width() as i32, cap.image.height() as i32);
        let bright: Vec<u32> = cap
            .image
            .as_raw()
            .chunks_exact(4)
            .map(|p| ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32)
            .collect();
        let mut dim = vec![0u32; bright.len()];
        gfx::scale_into(&mut dim, &bright, DIM);
        Ok(Self { image: cap.image, bright, dim, w, h, origin: cap.origin, monitors: cap.monitors })
    }

    fn monitor_at(&self, x: f32, y: f32) -> MonitorRect {
        let (x, y) = (x as i32, y as i32);
        self.monitors
            .iter()
            .copied()
            .find(|m| x >= m.0 && x < m.0 + m.2 && y >= m.1 && y < m.1 + m.3)
            .unwrap_or(self.monitors.first().copied().unwrap_or((0, 0, self.w, self.h, 1.0)))
    }
}

struct Outro {
    start: Instant,
    card: Pixmap,
    from: (f32, f32, f32, f32),
    to: (f32, f32, f32, f32),
    scale: f32,
    msg: &'static str,
}

struct App {
    window: Option<Rc<Window>>,
    _context: Option<Context<Rc<Window>>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    proxy: EventLoopProxy<UserEvent>,
    _tray: Option<platform::Tray>,
    text: Text,
    cfg: Config,
    jobs: Jobs,
    update_pending: Option<String>,
    quit: bool,
    hotkeys: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    hotkeys_paused: bool,
    pending_reply: Option<Sender<String>>,

    snip_mode: SnipMode,
    bar: Option<ModeBar>,
    bar_hover: Option<BarBtn>,
    win_rects: Vec<(i32, i32, i32, i32)>,
    lasso: Vec<(f32, f32)>,
    lasso_outline: Option<(Pixmap, i32)>,
    free: bool,
    history_done: bool,
    panel_icons: Vec<Option<Pixmap>>,

    mode: Mode,
    shot: Option<Shot>,
    shown_at: Instant,
    edit_at: Instant,
    cursor: (f32, f32),
    shift: bool,
    ctrl: bool,
    drag_start: Option<(f32, f32)>,
    sel: (i32, i32, i32, i32),

    tool: Tool,
    color: usize,
    width: f32,
    shapes: Vec<Shape>,
    active: Option<Shape>,
    base: Option<Pixmap>,
    committed: Option<Pixmap>,
    toolbar: Option<Toolbar>,
    hover: Option<Btn>,
    panel: Option<Panel>,
    panel_hover: Option<PanelBtn>,
    cursor_icon: CursorIcon,
    width_changed: Option<Instant>,
    outro: Option<Outro>,
}

fn rect_from(a: (f32, f32), b: (f32, f32), w: i32, h: i32) -> (i32, i32, i32, i32) {
    let x0 = (a.0.min(b.0) as i32).clamp(0, w);
    let x1 = (a.0.max(b.0) as i32).clamp(0, w);
    let y0 = (a.1.min(b.1) as i32).clamp(0, h);
    let y1 = (a.1.max(b.1) as i32).clamp(0, h);
    (x0, y0, x1 - x0, y1 - y0)
}

fn ms_since(t: Instant) -> f32 {
    t.elapsed().as_secs_f32() * 1000.0
}

impl App {
    fn new(proxy: EventLoopProxy<UserEvent>, cfg: Config, hotkeys: GlobalHotKeyManager) -> Self {
        let now = Instant::now();
        let snip_mode = SnipMode::from_key(&cfg.mode);
        Self {
            window: None,
            _context: None,
            surface: None,
            proxy,
            _tray: None,
            text: Text::load(),
            cfg,
            jobs: Jobs::start(),
            update_pending: None,
            quit: false,
            hotkeys,
            registered: Vec::new(),
            hotkeys_paused: false,
            pending_reply: None,
            snip_mode,
            bar: None,
            bar_hover: None,
            win_rects: Vec::new(),
            lasso: Vec::new(),
            lasso_outline: None,
            free: false,
            history_done: false,
            panel_icons: Vec::new(),
            mode: Mode::Hidden,
            shot: None,
            shown_at: now,
            edit_at: now,
            cursor: (0.0, 0.0),
            shift: false,
            ctrl: false,
            drag_start: None,
            sel: (0, 0, 0, 0),
            tool: Tool::Arrow,
            color: 0,
            width: 4.0,
            shapes: Vec::new(),
            active: None,
            base: None,
            committed: None,
            toolbar: None,
            hover: None,
            panel: None,
            panel_hover: None,
            cursor_icon: CursorIcon::Crosshair,
            width_changed: None,
            outro: None,
        }
    }

    fn ui_scale(&self) -> f32 {
        let Some(shot) = &self.shot else { return 1.0 };
        let (x, y) = if self.mode == Mode::Edit {
            (self.sel.0 as f32 + self.sel.2 as f32 / 2.0, self.sel.1 as f32 + self.sel.3 as f32 / 2.0)
        } else {
            self.cursor
        };
        shot.monitor_at(x, y).4.clamp(1.0, 3.0)
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        if self.cursor_icon != icon {
            self.cursor_icon = icon;
            if let Some(w) = &self.window {
                w.set_cursor(icon);
            }
        }
    }

    // ── Przejścia między trybami ────────────────────────────────────────────

    fn start_snip(&mut self) {
        if self.mode != Mode::Hidden {
            return;
        }
        // Okna zbieramy przed zrzutem (tryb „Okno”), od najwyższego.
        let wins = winutil::window_rects();
        let shot = match Shot::take() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Błąd zrzutu: {e}");
                if let Some(tx) = self.pending_reply.take() {
                    let _ = tx.send(format!("err {e}"));
                }
                return;
            }
        };
        self.win_rects = wins
            .into_iter()
            .map(|(x, y, w, h)| (x - shot.origin.0, y - shot.origin.1, w, h))
            .collect();
        self.snip_mode = SnipMode::from_key(&self.cfg.mode);
        let Some(window) = self.window.clone() else { return };
        window.set_outer_position(PhysicalPosition::new(shot.origin.0, shot.origin.1));
        let _ = window.request_inner_size(PhysicalSize::new(shot.w as u32, shot.h as u32));
        if let (Some(surface), Some(w), Some(h)) =
            (self.surface.as_mut(), NonZeroU32::new(shot.w as u32), NonZeroU32::new(shot.h as u32))
        {
            let _ = surface.resize(w, h);
        }
        self.cursor = platform::cursor_pos()
            .map(|(x, y)| ((x - shot.origin.0) as f32, (y - shot.origin.1) as f32))
            .unwrap_or((0.0, 0.0));
        let m = shot.monitor_at(self.cursor.0, self.cursor.1);
        self.bar = Some(ModeBar::layout((m.0, m.1, m.2, m.3), m.4.clamp(1.0, 3.0)));
        self.bar_hover = None;
        self.shot = Some(shot);
        self.mode = Mode::Select;
        self.shown_at = Instant::now();
        self.drag_start = None;
        self.lasso.clear();
        self.lasso_outline = None;
        self.free = false;
        self.history_done = false;
        self.shapes.clear();
        self.active = None;
        self.toolbar = None;
        self.hover = None;
        self.panel = None;
        self.panel_hover = None;
        self.cursor_icon = CursorIcon::Crosshair;
        window.set_cursor(CursorIcon::Crosshair);

        // Pierwsza klatka = dokładnie to, co jest na ekranie, więc nic nie mignie.
        self.compose();
        window.set_visible(true);
        window.focus_window();
        self.compose();
        window.request_redraw();
    }

    fn begin_edit(&mut self, sel: (i32, i32, i32, i32)) {
        let Some(shot) = &self.shot else { return };
        let (x, y, w, h) = sel;
        let mut crop = image::imageops::crop_imm(&shot.image, x as u32, y as u32, w as u32, h as u32).to_image();
        for p in crop.pixels_mut() {
            p.0[3] = 255;
        }
        let Some(size) = IntSize::from_wh(w as u32, h as u32) else { return };
        let Some(pm) = Pixmap::from_vec(crop.into_raw(), size) else { return };
        let mon = shot.monitor_at(x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);

        self.sel = sel;
        self.mode = Mode::Edit;
        self.free = false;
        self.lasso_outline = None;
        self.bar = None;
        self.base = Some(pm.clone());
        self.committed = Some(pm);
        self.shapes.clear();
        self.active = None;
        self.edit_at = Instant::now();
        let s = mon.4.clamp(1.0, 3.0);
        let mrect = (mon.0, mon.1, mon.2, mon.3);
        self.toolbar = Some(Toolbar::layout(sel, mrect, s));
        self.panel = Some(Panel::layout(sel, mrect, s, &self.cfg.apps));
        self.panel_icons = self
            .cfg
            .apps
            .iter()
            .map(|a| crate::icons::load(a).and_then(|i| crate::icons::to_pixmap(&i)))
            .collect();
        self.panel_hover = None;
        sounds::play(Sound::Snip);
        self.auto_copy();
        self.request_redraw();
    }

    /// Tryb odręczny: wycinek w kształcie obrysu (poza nim przezroczysto).
    fn begin_edit_free(&mut self, pts: Vec<(f32, f32)>) {
        let Some(shot) = &self.shot else { return };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &pts {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        let sel = rect_from((x0, y0), (x1, y1), shot.w, shot.h);
        if sel.2 < 4 || sel.3 < 4 {
            return;
        }
        self.begin_edit(sel);
        let (sx, sy) = (sel.0 as f32, sel.1 as f32);
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(pts[0].0 - sx, pts[0].1 - sy);
        for p in &pts[1..] {
            pb.line_to(p.0 - sx, p.1 - sy);
        }
        pb.close();
        let Some(path) = pb.finish() else { return };
        let Some(mut mask) = tiny_skia::Mask::new(sel.2 as u32, sel.3 as u32) else { return };
        mask.fill_path(&path, tiny_skia::FillRule::Winding, true, tiny_skia::Transform::identity());
        if let Some(base) = self.base.as_mut() {
            for (px, &m) in base.data_mut().chunks_exact_mut(4).zip(mask.data()) {
                if m < 255 {
                    for c in px.iter_mut() {
                        *c = ((*c as u32 * m as u32 + 127) / 255) as u8;
                    }
                }
            }
            self.committed = Some(base.clone());
        }
        // Obrys do pokazania w edycji.
        let pad = 6;
        if let Some(mut outline) = Pixmap::new(sel.2 as u32 + 2 * pad as u32, sel.3 as u32 + 2 * pad as u32) {
            let mut paint = tiny_skia::Paint::default();
            paint.anti_alias = true;
            let c = accent_light();
            paint.set_color_rgba8(c.0, c.1, c.2, 255);
            let st = tiny_skia::Stroke { width: 2.5, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
            outline.stroke_path(&path, &paint, &st, tiny_skia::Transform::from_translate(pad as f32, pad as f32), None);
            self.lasso_outline = Some((outline, pad));
        }
        self.free = true;
        self.auto_copy();
    }

    /// Aktualny wycinek (z rysunkami) jako obraz.
    fn current_image(&self) -> Option<Arc<RgbaImage>> {
        let c = self.committed.as_ref()?;
        RgbaImage::from_raw(c.width(), c.height(), c.clone().take_demultiplied()).map(Arc::new)
    }

    /// Zadanie dla kolejki + historia + ewentualny auto-zapis.
    fn push_job(&mut self, mut job: Job) {
        job.history = !self.history_done;
        self.history_done = true;
        if self.cfg.auto_save && matches!(job.save, Save::No) {
            job.save = Save::Auto(self.cfg.save_dir());
        }
        self.jobs.push(job);
    }

    /// Od razu do schowka — po zaznaczeniu i po każdym rysunku.
    fn auto_copy(&self) {
        if self.cfg.auto_copy {
            if let Some(img) = self.current_image() {
                self.jobs.push(Job::copy(img));
            }
        }
    }

    fn rebuild_committed(&mut self) {
        if let Some(base) = &self.base {
            let mut pm = base.clone();
            for sh in &self.shapes {
                sh.render(&mut pm);
            }
            self.committed = Some(pm);
        }
    }

    /// Kopiuj / Zapisz / Zapisz jako / Wyślij do.
    fn act(&mut self, action: Action) {
        if self.mode != Mode::Edit {
            return;
        }
        let Some(img) = self.current_image() else { return };
        let dir = self.cfg.save_dir();
        let job = match action {
            Action::Copy => Job::copy(img),
            Action::Save => Job { save: Save::Auto(dir), ..Job::copy(img) },
            Action::SaveAs => Job { save: Save::Ask(dir), ..Job::copy(img) },
            Action::Send(i) => {
                let Some(t) = self.cfg.apps.get(i).cloned() else { return };
                Job { send: Some(t), ..Job::copy(img) }
            }
        };
        self.push_job(job);
        match action {
            // Okno zapisu / inna aplikacja musi być widoczna — znikamy od razu.
            Action::SaveAs | Action::Send(_) => self.hide(),
            Action::Copy => self.start_outro(t("Skopiowano do schowka")),
            Action::Save => self.start_outro(t("Zapisano i skopiowano")),
        }
    }

    /// Animacja: wycinek odlatuje do rogu + powiadomienie.
    fn start_outro(&mut self, msg: &'static str) {
        let Some(card) = self.committed.take() else { return };
        let Some(shot) = &self.shot else { return };
        let (x, y, sw, sh) = self.sel;
        let mon = shot.monitor_at(x as f32 + sw as f32 / 2.0, y as f32 + sh as f32 / 2.0);
        let s = mon.4.clamp(1.0, 3.0);
        let max_w = 300.0 * s;
        let max_h = 200.0 * s;
        let k = (max_w / sw as f32).min(max_h / sh as f32).min(1.0);
        let (cw, ch) = (sw as f32 * k, sh as f32 * k);
        let margin = 28.0 * s;
        let to = (
            (mon.0 + mon.2) as f32 - margin - cw,
            (mon.1 + mon.3) as f32 - 64.0 * s - ch,
            cw,
            ch,
        );
        self.outro = Some(Outro {
            start: Instant::now(),
            card,
            from: (x as f32, y as f32, sw as f32, sh as f32),
            to,
            scale: s,
            msg,
        });
        self.mode = Mode::Outro;
        self.toolbar = None;
        self.panel = None;
        self.active = None;
        self.set_cursor(CursorIcon::Default);
        self.request_redraw();
    }

    fn hide(&mut self) {
        // Zamknięcie edycji bez akcji — wycinek i tak trafia do historii.
        if self.mode == Mode::Edit && !self.history_done {
            if let Some(img) = self.current_image() {
                let job = Job { copy: false, ..Job::copy(img) };
                self.push_job(job);
            }
        }
        if let Some(w) = &self.window {
            w.set_visible(false);
        }
        if let Some(tx) = self.pending_reply.take() {
            let _ = tx.send("done".into());
        }
        self.bar = None;
        self.lasso.clear();
        self.lasso_outline = None;
        self.mode = Mode::Hidden;
        self.shot = None;
        self.base = None;
        self.committed = None;
        self.toolbar = None;
        self.panel = None;
        self.outro = None;
        self.active = None;
        self.drag_start = None;
        if self.update_pending.is_some() {
            self.quit = true; // about_to_wait uruchomi nową wersję
        }
    }

    // ── Rysowanie klatki ────────────────────────────────────────────────────

    /// Rysuje klatkę. Zwraca true, jeśli trwa animacja (trzeba narysować następną).
    fn compose(&mut self) -> bool {
        let mut animating = false;
        let scale = self.ui_scale();
        let (Some(shot), Some(surface)) = (self.shot.as_ref(), self.surface.as_mut()) else { return false };
        let Ok(mut buf) = surface.buffer_mut() else { return false };
        if buf.len() != shot.bright.len() {
            return true; // okno jeszcze nie ma docelowego rozmiaru
        }
        let mut fr = Frame { buf: &mut buf[..], w: shot.w, h: shot.h };
        let s = scale;
        let text = &self.text;

        match self.mode {
            Mode::Hidden => {}
            Mode::Select | Mode::Edit => {
                // Płynne przyciemnienie ekranu.
                let tf = ms_since(self.shown_at) / FADE_IN_MS;
                let fade = ease_out_cubic(tf);
                if tf < 1.0 {
                    animating = true;
                    let k = 256 - ((256 - DIM) as f32 * fade) as u32;
                    gfx::scale_into(fr.buf, &shot.bright, k);
                } else {
                    fr.buf.copy_from_slice(&shot.dim);
                }
                let fade_a = (fade * 255.0) as u32;

                if self.mode == Mode::Select {
                    let dragging = self.drag_start.is_some();
                    let drag_rect = self
                        .drag_start
                        .map(|st| rect_from(st, self.cursor, shot.w, shot.h))
                        .filter(|r| r.2 >= 4 && r.3 >= 4 && self.snip_mode != SnipMode::Free);
                    let over_bar = self.bar.as_ref().is_some_and(|b| b.contains(self.cursor.0, self.cursor.1));
                    let highlight = drag_rect.or_else(|| {
                        if over_bar {
                            return None;
                        }
                        match self.snip_mode {
                            SnipMode::Window => window_at(&self.win_rects, self.cursor, shot.w, shot.h),
                            SnipMode::Screen => {
                                let m = shot.monitor_at(self.cursor.0, self.cursor.1);
                                Some((m.0, m.1, m.2, m.3))
                            }
                            _ => None,
                        }
                    });
                    if let Some(sel) = highlight {
                        fr.copy_region(&shot.bright, sel.0, sel.1, sel.2, sel.3);
                        draw_selection(&mut fr, sel, s, if dragging { 1.0 } else { 0.0 });
                        size_pill(&mut fr, text, shot, sel, s, None);
                    } else if self.snip_mode == SnipMode::Free && dragging {
                        draw_lasso(&mut fr, &self.lasso, s);
                    } else if !over_bar && matches!(self.snip_mode, SnipMode::Rect | SnipMode::Free) {
                        // Celownik + współrzędne przy kursorze.
                        let m = shot.monitor_at(self.cursor.0, self.cursor.1);
                        let (cx, cy) = (self.cursor.0 as i32, self.cursor.1 as i32);
                        let a = fade_a * 70 / 255;
                        fr.fill_rect(m.0, cy, m.2, 1, accent_light(), a);
                        fr.fill_rect(cx, m.1, 1, m.3, accent_light(), a);
                        fr.fill_rect(cx - 3, cy - 3, 7, 7, accent_light(), fade_a);
                        fr.fill_rect(cx - 1, cy - 1, 3, 3, (0xFF, 0xFF, 0xFF), fade_a);
                        let label = format!("{} · {}", cx + shot.origin.0 - m.0, cy + shot.origin.1 - m.1);
                        let px = 12.0 * s;
                        let lw = text.measure(&label, px) + 24.0 * s;
                        let mut lx = self.cursor.0 + 16.0 * s;
                        let mut ly = self.cursor.1 + 18.0 * s;
                        if lx + lw > (m.0 + m.2) as f32 {
                            lx = self.cursor.0 - 16.0 * s - lw;
                        }
                        if ly + px * 2.0 > (m.1 + m.3) as f32 {
                            ly = self.cursor.1 - 18.0 * s - px * 1.9;
                        }
                        pill(&mut fr, text, &label, lx, ly, px, s, fade_a * 230 / 255, false);
                    }
                    // Pasek trybów u góry + podpowiedź.
                    if let Some(bar) = &self.bar {
                        let slide = ((1.0 - fade) * -12.0 * s) as i32;
                        if let Some(pm) = bar.render(self.snip_mode, self.bar_hover) {
                            fr.blit_alpha(&pm, bar.x - bar.margin, bar.y - bar.margin + slide, fade_a);
                        }
                        for (label, lx, base, active) in bar.labels(self.snip_mode) {
                            let col = if active { (0xFF, 0xFF, 0xFF) } else { (0xC8, 0xB8, 0xDA) };
                            text.draw(&mut fr, label, lx, base + slide as f32, 13.5 * s, col, fade_a);
                        }
                        if !dragging {
                            let hint = self.snip_mode.hint();
                            let px = 13.0 * s;
                            let hw = text.measure(hint, px) + 24.0 * s;
                            let hx = bar.x as f32 + (bar.w as f32 - hw) / 2.0;
                            let hy = (bar.y + bar.h) as f32 + 10.0 * s + slide as f32;
                            pill(&mut fr, text, hint, hx, hy, px, s, fade_a * 230 / 255, false);
                        }
                    }
                } else {
                    let te = ms_since(self.edit_at) / TOOLBAR_IN_MS;
                    let e = ease_out_cubic(te);
                    if te < 1.0 {
                        animating = true;
                    }
                    let sel = self.sel;
                    let free = self.free;
                    let blit = |fr: &mut Frame, pm: &Pixmap| {
                        if free {
                            fr.blit_alpha(pm, sel.0, sel.1, 255);
                        } else {
                            fr.blit_opaque(pm, sel.0, sel.1);
                        }
                    };
                    if let Some(active) = &self.active {
                        if let Some(c) = &self.committed {
                            let mut tmp = c.clone();
                            active.render(&mut tmp);
                            blit(&mut fr, &tmp);
                        }
                    } else if let Some(c) = &self.committed {
                        blit(&mut fr, c);
                    }
                    if let Some((outline, pad)) = &self.lasso_outline {
                        fr.blit_alpha(outline, sel.0 - pad, sel.1 - pad, (e * 255.0) as u32);
                    } else {
                        draw_selection(&mut fr, sel, s, e);
                    }

                    let width_info = match self.width_changed {
                        Some(t) if t.elapsed() < Duration::from_millis(1400) => {
                            animating = true;
                            Some(self.width)
                        }
                        _ => None,
                    };
                    size_pill(&mut fr, text, shot, sel, s, width_info);

                    if let Some(tb) = &self.toolbar {
                        if let Some(pm) = tb.render(self.tool, self.color, self.hover) {
                            let dir = if tb.above { -1.0 } else { 1.0 };
                            let off = ((1.0 - e) * 14.0 * s * dir) as i32;
                            fr.blit_alpha(&pm, tb.x - tb.margin, tb.y - tb.margin + off, (e * 255.0) as u32);
                        }
                    }
                    if let Some(p) = &self.panel {
                        if let Some(pm) = p.render(self.panel_hover, &self.panel_icons) {
                            let dir = if p.right_side { -1.0 } else { 1.0 };
                            let off = (1.0 - e) * 18.0 * s * dir;
                            let a = (e * 255.0) as u32;
                            fr.blit_alpha(&pm, p.x - p.margin + off as i32, p.y - p.margin, a);
                            for l in p.labels(self.panel_hover, &self.panel_icons) {
                                let x = match l.right {
                                    Some(r) => r - text.measure(&l.text, l.px),
                                    None => l.x,
                                } + off;
                                text.draw(&mut fr, &l.text, x, l.baseline, l.px, l.color, l.alpha * a / 255);
                            }
                        }
                    }
                }
            }
            Mode::Outro => {
                let Some(o) = &self.outro else { return false };
                let t = ms_since(o.start) / OUTRO_MS;
                animating = true;
                // Ekran rozjaśnia się z powrotem.
                let kb = ease_out_cubic(t / 0.45);
                let k = DIM + ((256 - DIM) as f32 * kb) as u32;
                gfx::scale_into(fr.buf, &shot.bright, k);

                // Wycinek odlatuje do rogu.
                let p = ease_in_out_cubic(t / 0.5);
                let r = (
                    lerp(o.from.0, o.to.0, p),
                    lerp(o.from.1, o.to.1, p),
                    lerp(o.from.2, o.to.2, p),
                    lerp(o.from.3, o.to.3, p),
                );
                let out = 1.0 - ease_out_cubic((t - 0.85) / 0.15);
                let op = (out * 255.0) as u32;
                let os = o.scale;
                let (rx, ry, rw, rh) = (r.0 as i32, r.1 as i32, r.2 as i32, r.3 as i32);
                fr.shadow(rx, ry, rw, rh, (10.0 * os * p) as i32 + 1, op);
                fr.outline(rx, ry, rw, rh, (2.0 * os) as i32, accent_light(), op);
                fr.blit_scaled(&o.card, rx, ry, rw, rh, op);

                // Powiadomienie.
                let ta = ease_out_cubic((t - 0.38) / 0.15) * out;
                if ta > 0.0 {
                    let msg = o.msg;
                    let px = 14.0 * os;
                    let pw = text.measure(msg, px) + 24.0 * os;
                    let slide = (1.0 - ta) * 8.0 * os;
                    let py = o.to.1 - px * 1.9 - 10.0 * os + slide;
                    pill(&mut fr, text, msg, o.to.0 + o.to.2 - pw, py, px, os, (ta * 255.0) as u32, true);
                }
                if t >= 1.0 {
                    animating = false;
                }
            }
        }
        let _ = buf.present();
        animating
    }

    // ── Akcje edycji ────────────────────────────────────────────────────────

    fn press_button(&mut self, b: Btn) {
        sounds::play(Sound::Click);
        match b {
            Btn::Tool(t) => self.tool = t,
            Btn::Color(i) => self.color = i,
            Btn::Undo => {
                if self.shapes.pop().is_some() {
                    self.rebuild_committed();
                    self.auto_copy();
                }
            }
            Btn::Done => {
                self.act(Action::Save);
                return;
            }
            Btn::Close => {
                self.hide();
                return;
            }
        }
        self.request_redraw();
    }

    fn sel_local(&self) -> (f32, f32) {
        (self.cursor.0 - self.sel.0 as f32, self.cursor.1 - self.sel.1 as f32)
    }

    fn inside_sel(&self) -> bool {
        let (x, y) = self.cursor;
        let (sx, sy, sw, sh) = self.sel;
        x >= sx as f32 && y >= sy as f32 && x < (sx + sw) as f32 && y < (sy + sh) as f32
    }
}

/// Ramka zaznaczenia: fioletowa poświata, czerwona krawędź, jasne narożniki.
fn draw_selection(fr: &mut Frame, sel: (i32, i32, i32, i32), s: f32, corner_t: f32) {
    let (x, y, w, h) = sel;
    let bw = (2.0 * s).round().max(1.0) as i32;
    let glow_w = (10.0 * s) as i32;
    for i in 0..glow_w {
        let a = 60 * (glow_w - i) as u32 / glow_w as u32;
        fr.outline(x - bw - i, y - bw - i, w + 2 * (bw + i), h + 2 * (bw + i), 1, glow(), a / 2 + 4);
    }
    // Ramka z gradientem (jasny akcent ↔ fiolet), narożniki pasują do siebie.
    let (c1, c2) = (accent_light(), glow());
    fr.fill_gradient(x - bw, y - bw, w + 2 * bw, bw, c1, c2, 0.0, 1.0, true);
    fr.fill_gradient(x - bw, y + h, w + 2 * bw, bw, c2, c1, 0.0, 1.0, true);
    fr.fill_gradient(x - bw, y, bw, h, c1, c2, 0.0, 1.0, false);
    fr.fill_gradient(x + w, y, bw, h, c2, c1, 0.0, 1.0, false);

    let len = ((18.0 * s) * corner_t) as i32;
    let th = (4.0 * s).round() as i32;
    if len > 0 {
        let c = ov_corner();
        fr.fill_rect(x - th, y - th, len, th, c, 255);
        fr.fill_rect(x - th, y - th, th, len, c, 255);
        fr.fill_rect(x + w + th - len, y - th, len, th, c, 255);
        fr.fill_rect(x + w, y - th, th, len, c, 255);
        fr.fill_rect(x - th, y + h, len, th, c, 255);
        fr.fill_rect(x - th, y + h + th - len, th, len, c, 255);
        fr.fill_rect(x + w + th - len, y + h, len, th, c, 255);
        fr.fill_rect(x + w, y + h + th - len, th, len, c, 255);
    }
}

/// Podpis z rozmiarem zaznaczenia (i grubością pędzla po zmianie kółkiem).
fn size_pill(fr: &mut Frame, text: &Text, shot: &Shot, sel: (i32, i32, i32, i32), s: f32, width: Option<f32>) {
    let label = match width {
        Some(wd) => tf("{} × {}  ·  grubość {} px", &[&sel.2, &sel.3, &(wd as i32)]),
        None => format!("{} × {}", sel.2, sel.3),
    };
    let px = 13.0 * s;
    let ph = px * 1.9;
    let mon = shot.monitor_at(sel.0 as f32, sel.1 as f32);
    let mut y = sel.1 as f32 - ph - 10.0 * s;
    if y < mon.1 as f32 {
        y = sel.1 as f32 + 10.0 * s;
    }
    pill(fr, text, &label, sel.0 as f32, y, px, s, 255, false);
}

/// Najwyższe okno pod kursorem (przycięte do ekranu).
fn window_at(rects: &[(i32, i32, i32, i32)], c: (f32, f32), w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
    let (cx, cy) = (c.0 as i32, c.1 as i32);
    rects.iter().find(|r| cx >= r.0 && cx < r.0 + r.2 && cy >= r.1 && cy < r.1 + r.3).map(|r| {
        let x0 = r.0.clamp(0, w);
        let y0 = r.1.clamp(0, h);
        let x1 = (r.0 + r.2).clamp(0, w);
        let y1 = (r.1 + r.3).clamp(0, h);
        (x0, y0, x1 - x0, y1 - y0)
    })
}

/// Linia obrysu w trybie odręcznym (podczas rysowania).
fn draw_lasso(fr: &mut Frame, pts: &[(f32, f32)], s: f32) {
    if pts.len() < 2 {
        return;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    let pad = 6.0 * s;
    let (ox, oy) = (x0 - pad, y0 - pad);
    let Some(mut pm) = Pixmap::new((x1 - x0 + 2.0 * pad).ceil() as u32 + 1, (y1 - y0 + 2.0 * pad).ceil() as u32 + 1) else { return };
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(pts[0].0 - ox, pts[0].1 - oy);
    for p in &pts[1..] {
        pb.line_to(p.0 - ox, p.1 - oy);
    }
    if let Some(path) = pb.finish() {
        let mut paint = tiny_skia::Paint::default();
        paint.anti_alias = true;
        let c = accent_light();
        paint.set_color_rgba8(c.0, c.1, c.2, 255);
        let st = tiny_skia::Stroke {
            width: 2.5 * s,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &st, tiny_skia::Transform::identity(), None);
    }
    fr.blit_alpha(&pm, ox as i32, oy as i32, 255);
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        // Okno tworzymy raz i trzymamy ukryte — pokazanie go jest natychmiastowe.
        let attrs = WindowAttributes::default()
            .with_title("SnapCiach - nakladka")
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        #[cfg(windows)]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs.with_skip_taskbar(true)
        };
        let window = Rc::new(event_loop.create_window(attrs).expect("nie można utworzyć okna"));
        window.set_cursor(CursorIcon::Crosshair);
        let context = Context::new(window.clone()).expect("softbuffer context");
        let surface = Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.window = Some(window);
        self._context = Some(context);
        self.surface = Some(surface);

        self.apply_hotkeys();
        let proxy = self.proxy.clone();
        self._tray = platform::create_tray(move |a| {
            let proxy = proxy.clone();
            // Chwila na zniknięcie menu, żeby nie trafiło na zrzut.
            std::thread::spawn(move || {
                if matches!(a, TrayAction::Snip) {
                    std::thread::sleep(Duration::from_millis(220));
                }
                let _ = proxy.send_event(UserEvent::Tray(a));
            });
        });
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Hotkey => {
                if !self.hotkeys_paused {
                    self.start_snip();
                }
            }
            UserEvent::Tray(TrayAction::Snip) | UserEvent::SnipNow => self.start_snip(),
            UserEvent::Tray(TrayAction::OpenFolder) => platform::open_folder(&self.cfg.save_dir()),
            UserEvent::Tray(TrayAction::OpenWindow | TrayAction::Settings) => open_main_window(),
            UserEvent::Tray(TrayAction::Quit) => event_loop.exit(),
            UserEvent::Ipc(cmd, reply) => self.handle_ipc(event_loop, &cmd, reply),
            UserEvent::UpdateReady(v) => {
                eprintln!("Pobrano SnapCiach {v}");
                self.update_pending = Some(v);
                if self.mode == Mode::Hidden {
                    self.quit = true;
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.quit {
            if self.update_pending.is_some() {
                update::restart();
            }
            event_loop.exit();
        }
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.mode == Mode::Hidden && !matches!(event, WindowEvent::RedrawRequested) {
            return;
        }
        match event {
            WindowEvent::RedrawRequested => {
                let animating = self.compose();
                if self.mode == Mode::Outro && !animating {
                    self.hide();
                } else if animating {
                    self.request_redraw();
                }
            }
            WindowEvent::Resized(_) => self.request_redraw(),
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.ctrl = m.state().control_key();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                match self.mode {
                    Mode::Select => {
                        if self.snip_mode == SnipMode::Free && self.drag_start.is_some() {
                            let last = self.lasso.last().copied().unwrap_or((-9.0, -9.0));
                            if (self.cursor.0 - last.0).abs() + (self.cursor.1 - last.1).abs() >= 2.0 {
                                self.lasso.push(self.cursor);
                            }
                        }
                        let bh = self.bar.as_ref().and_then(|b| b.hit(self.cursor.0, self.cursor.1));
                        if bh != self.bar_hover {
                            if bh.is_some() {
                                sounds::play(Sound::Hover);
                            }
                            self.bar_hover = bh;
                            self.set_cursor(if bh.is_some() { CursorIcon::Pointer } else { CursorIcon::Crosshair });
                        }
                        self.request_redraw();
                    }
                    Mode::Edit => {
                        if let Some(mut active) = self.active.take() {
                            let p = self.sel_local();
                            if active.tool.is_freehand() {
                                let last = *active.pts.last().unwrap();
                                if (p.0 - last.0).abs() + (p.1 - last.1).abs() >= 1.5 {
                                    active.pts.push(p);
                                }
                            } else {
                                let a = active.pts[0];
                                active.pts[1] = if self.shift { Shape::constrain(active.tool, a, p) } else { p };
                            }
                            self.active = Some(active);
                            self.request_redraw();
                        } else {
                            let (cx, cy) = self.cursor;
                            let hover = self.toolbar.as_ref().and_then(|t| t.hit(cx, cy));
                            let phover = self.panel.as_ref().and_then(|p| p.hit(cx, cy));
                            let over_ui = self.toolbar.as_ref().is_some_and(|t| t.contains(cx, cy))
                                || self.panel.as_ref().is_some_and(|p| p.contains(cx, cy));
                            self.set_cursor(if over_ui { CursorIcon::Pointer } else { CursorIcon::Crosshair });
                            if hover != self.hover || phover != self.panel_hover {
                                if (hover.is_some() && hover != self.hover) || (phover.is_some() && phover != self.panel_hover) {
                                    sounds::play(Sound::Hover);
                                }
                                self.hover = hover;
                                self.panel_hover = phover;
                                self.request_redraw();
                            }
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match (self.mode, button, state) {
                (Mode::Outro, ..) => {}
                (_, MouseButton::Right, ElementState::Pressed) => self.hide(),
                (Mode::Select, MouseButton::Left, ElementState::Pressed) => {
                    if let Some(b) = self.bar.as_ref().and_then(|b| b.hit(self.cursor.0, self.cursor.1)) {
                        match b {
                            BarBtn::Close => self.hide(),
                            BarBtn::Mode(m) => self.set_snip_mode(m),
                        }
                        return;
                    }
                    if self.bar.as_ref().is_some_and(|b| b.contains(self.cursor.0, self.cursor.1)) {
                        return;
                    }
                    self.drag_start = Some(self.cursor);
                    self.lasso.clear();
                    self.lasso.push(self.cursor);
                }
                (Mode::Select, MouseButton::Left, ElementState::Released) => {
                    let Some(shot) = &self.shot else { return };
                    let Some(start) = self.drag_start.take() else { return };
                    let m = shot.monitor_at(self.cursor.0, self.cursor.1);
                    let monitor = (m.0, m.1, m.2, m.3);
                    let sel = rect_from(start, self.cursor, shot.w, shot.h);
                    let dragged = sel.2 >= 4 && sel.3 >= 4;
                    match self.snip_mode {
                        SnipMode::Free => {
                            let pts = std::mem::take(&mut self.lasso);
                            if pts.len() >= 3 && dragged {
                                self.begin_edit_free(pts);
                            } else {
                                self.begin_edit(monitor);
                            }
                        }
                        _ if dragged => self.begin_edit(sel),
                        SnipMode::Window => {
                            let r = window_at(&self.win_rects, self.cursor, shot.w, shot.h).unwrap_or(monitor);
                            self.begin_edit(r);
                        }
                        // Zwykły klik = cały monitor pod kursorem.
                        _ => self.begin_edit(monitor),
                    }
                }
                (Mode::Edit, MouseButton::Left, ElementState::Pressed) => {
                    if let Some(tb) = &self.toolbar {
                        if tb.contains(self.cursor.0, self.cursor.1) {
                            if let Some(b) = tb.hit(self.cursor.0, self.cursor.1) {
                                self.press_button(b);
                            }
                            return;
                        }
                    }
                    if let Some(p) = &self.panel {
                        if p.contains(self.cursor.0, self.cursor.1) {
                            match p.hit(self.cursor.0, self.cursor.1) {
                                Some(PanelBtn::Copy) => self.act(Action::Copy),
                                Some(PanelBtn::Save) => self.act(Action::Save),
                                Some(PanelBtn::SaveAs) => self.act(Action::SaveAs),
                                Some(PanelBtn::Send(i)) => self.act(Action::Send(i)),
                                None => {}
                            }
                            return;
                        }
                    }
                    if self.inside_sel() {
                        let p = self.sel_local();
                        let pts = if self.tool.is_freehand() { vec![p] } else { vec![p, p] };
                        self.active = Some(Shape { tool: self.tool, color: PALETTE[self.color], width: self.width, pts });
                    } else {
                        // Klik poza zaznaczeniem = zaznacz od nowa.
                        self.mode = Mode::Select;
                        self.toolbar = None;
                        self.panel = None;
                        self.shapes.clear();
                        self.base = None;
                        self.committed = None;
                        self.drag_start = Some(self.cursor);
                        self.set_cursor(CursorIcon::Crosshair);
                        self.request_redraw();
                    }
                }
                (Mode::Edit, MouseButton::Left, ElementState::Released) => {
                    if let Some(shape) = self.active.take() {
                        if !shape.is_empty() {
                            if let Some(c) = self.committed.as_mut() {
                                shape.render(c);
                            }
                            self.shapes.push(shape);
                            self.auto_copy();
                        }
                        self.request_redraw();
                    }
                }
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } if self.mode == Mode::Edit => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy != 0.0 {
                    self.width = (self.width + dy.signum()).clamp(1.0, 40.0);
                    self.width_changed = Some(Instant::now());
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                match (self.mode, code) {
                    (Mode::Outro, _) => {}
                    (_, KeyCode::Escape) => self.hide(),
                    (Mode::Select, KeyCode::Enter | KeyCode::NumpadEnter) => {
                        if let Some(shot) = &self.shot {
                            let m = shot.monitor_at(self.cursor.0, self.cursor.1);
                            self.begin_edit((m.0, m.1, m.2, m.3));
                            self.act(Action::Save);
                        }
                    }
                    (Mode::Edit, KeyCode::Enter | KeyCode::NumpadEnter) => self.act(Action::Save),
                    (Mode::Edit, KeyCode::KeyC) if self.ctrl => self.act(Action::Copy),
                    (Mode::Edit, KeyCode::KeyS) if self.ctrl && self.shift => self.act(Action::SaveAs),
                    (Mode::Edit, KeyCode::KeyS) if self.ctrl => self.act(Action::Save),
                    (Mode::Edit, KeyCode::KeyZ) if self.ctrl => self.press_button(Btn::Undo),
                    (Mode::Edit, code) => {
                        let btn = match code {
                            KeyCode::KeyP => Some(Btn::Tool(Tool::Pen)),
                            KeyCode::KeyM => Some(Btn::Tool(Tool::Marker)),
                            KeyCode::KeyL => Some(Btn::Tool(Tool::Line)),
                            KeyCode::KeyA => Some(Btn::Tool(Tool::Arrow)),
                            KeyCode::KeyR => Some(Btn::Tool(Tool::Rect)),
                            KeyCode::KeyE => Some(Btn::Tool(Tool::Ellipse)),
                            KeyCode::Digit1 => Some(Btn::Color(0)),
                            KeyCode::Digit2 => Some(Btn::Color(1)),
                            KeyCode::Digit3 => Some(Btn::Color(2)),
                            KeyCode::Digit4 => Some(Btn::Color(3)),
                            KeyCode::Digit5 => Some(Btn::Color(4)),
                            KeyCode::Digit6 => Some(Btn::Color(5)),
                            KeyCode::Digit7 => Some(Btn::Color(6)),
                            _ => None,
                        };
                        if let Some(b) = btn {
                            self.press_button(b);
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::Focused(false) => {
                // Alt+Tab podczas zaznaczania -> anuluj, żeby nakładka nie wisiała.
                if self.mode == Mode::Select && self.drag_start.is_none() {
                    self.hide();
                }
            }
            _ => {}
        }
    }
}

impl App {
    /// Rejestruje skróty z ustawień. Zwraca opisy błędów (np. skrót zajęty przez inny program).
    fn apply_hotkeys(&mut self) -> Vec<String> {
        let _ = self.hotkeys.unregister_all(&self.registered);
        self.registered.clear();
        let mut errors = Vec::new();
        let list = if self.cfg.hotkeys.is_empty() { config::default_hotkeys() } else { self.cfg.hotkeys.clone() };
        for text in list {
            match HotKey::from_str(&text) {
                Ok(hk) => match self.hotkeys.register(hk) {
                    Ok(()) => self.registered.push(hk),
                    Err(e) => errors.push(format!("{text}: {e}")),
                },
                Err(e) => errors.push(format!("{text}: {e}")),
            }
        }
        errors
    }

    fn set_snip_mode(&mut self, m: SnipMode) {
        self.snip_mode = m;
        self.cfg.mode = m.key().to_string();
        // Zapamiętaj wybór (okno aplikacji pokaże ten sam tryb).
        let mut on_disk = Config::load();
        on_disk.mode = self.cfg.mode.clone();
        let _ = on_disk.save();
        self.request_redraw();
    }

    /// Polecenia z okna SnapCiach.
    fn handle_ipc(&mut self, event_loop: &ActiveEventLoop, cmd: &str, reply: Sender<String>) {
        let (name, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match name {
            "ping" => {
                let _ = reply.send("pong".into());
            }
            "version" => {
                let v = self.update_pending.clone().unwrap_or_else(|| update::VERSION.to_string());
                let _ = reply.send(v);
            }
            "snip" => {
                if self.mode != Mode::Hidden {
                    let _ = reply.send("busy".into());
                    return;
                }
                if !arg.is_empty() {
                    self.cfg.mode = SnipMode::from_key(arg).key().to_string();
                }
                self.pending_reply = Some(reply);
                // Chwila na schowanie okna aplikacji, żeby nie trafiło na zrzut.
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(280));
                    let _ = proxy.send_event(UserEvent::SnipNow);
                });
            }
            "reload" => {
                self.cfg = Config::load();
                set_theme(&self.cfg.theme);
                crate::i18n::set_lang(&self.cfg.lang);
                if let Some(tr) = &self._tray {
                    tr.relabel();
                }
                sounds::set_enabled(self.cfg.sounds);
                let apps = self.cfg.apps.clone();
                std::thread::spawn(move || crate::icons::refresh(&apps, false));
                self.snip_mode = SnipMode::from_key(&self.cfg.mode);
                let errors = self.apply_hotkeys();
                let _ = reply.send(if errors.is_empty() { "ok".into() } else { format!("err {}", errors.join("; ")) });
            }
            "hotkeys" => {
                self.hotkeys_paused = arg == "off";
                let _ = reply.send("ok".into());
            }
            "update" => {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let answer = match update::check_and_install() {
                        Ok(Some(v)) => {
                            let _ = proxy.send_event(UserEvent::UpdateReady(v.clone()));
                            format!("new {v}")
                        }
                        Ok(None) if update::REPO.is_none() => "err ta wersja nie ma włączonych aktualizacji".into(),
                        Ok(None) => "latest".into(),
                        Err(e) => format!("err {e}"),
                    };
                    let _ = reply.send(answer);
                });
            }
            "quit" => {
                let _ = reply.send("ok".into());
                event_loop.exit();
            }
            _ => {
                let _ = reply.send("err nieznane polecenie".into());
            }
        }
    }
}

/// Otwiera (albo przywraca) główne okno SnapCiach.
pub fn open_main_window() {
    if winutil::focus_window(crate::ui::WINDOW_TITLE) {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
}

/// Program w tle: skróty, nakładka, zasobnik, aktualizacje.
pub fn run(updated: bool) {
    // Tylko jedna kopia agenta. Po aktualizacji („--updated”) czekamy, aż stara się zamknie.
    if updated {
        // Daj starej wersji chwilę na zwolnienie skrótów klawiszowych.
        std::thread::sleep(Duration::from_millis(1500));
    }
    let Some(_instance) = update::SingleInstance::acquire("SnapCiach-agent", updated) else { return };
    winutil::migrate_autostart();
    std::thread::spawn(winutil::refresh_icons_after_update);
    if !updated {
        // Nowa sesja (włączenie komputera / logowanie): okno pokaże powitanie Flint Studio raz.
        crate::ui::new_session();
    }

    let cfg = Config::load();
    set_theme(&cfg.theme);
    crate::i18n::set_lang(&cfg.lang);
    sounds::set_enabled(cfg.sounds);
    let apps = cfg.apps.clone();
    std::thread::spawn(move || crate::icons::refresh(&apps, false));
    let event_loop = EventLoop::<UserEvent>::with_user_event().build().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);

    let manager = GlobalHotKeyManager::new().expect("hotkey manager");
    let proxy = event_loop.create_proxy();
    let hk_proxy = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            let _ = hk_proxy.send_event(UserEvent::Hotkey);
        }
    }));

    // Polecenia z okna aplikacji.
    let ipc_proxy = proxy.clone();
    if let Err(e) = ipc::serve(move |req| {
        let _ = ipc_proxy.send_event(UserEvent::Ipc(req.cmd, req.reply));
    }) {
        eprintln!("IPC: {e}");
    }

    // Ciche aktualizacje: chwilę po starcie, potem co 6 godzin.
    if cfg.auto_update && update::REPO.is_some() {
        let up_proxy = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(10));
            loop {
                match update::check_and_install() {
                    Ok(Some(v)) => {
                        let _ = up_proxy.send_event(UserEvent::UpdateReady(v));
                        return;
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("Aktualizacja: {e}"),
                }
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        });
    }

    let mut app = App::new(proxy, cfg, manager);
    event_loop.run_app(&mut app).expect("run");
}

#[cfg(test)]
mod preview {
    use super::*;

    /// Renderuje przykładową klatkę do /tmp/snapciach_preview.png (podgląd wyglądu).
    #[test]
    fn render_preview() {
        let (w, h) = (1500i32, 820i32);
        let mut img = RgbaImage::new(w as u32, h as u32);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let v = (230 - (y / 8) as u8 % 40) as u8;
            *p = image::Rgba([v, v.saturating_sub((x / 30) as u8 % 20), 245, 255]);
            if y % 60 < 14 && x % 400 > 60 && x % 400 < 330 { *p = image::Rgba([40, 40, 60, 255]); }
        }
        let bright: Vec<u32> = img.as_raw().chunks_exact(4).map(|p| ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32).collect();
        let mut dim = vec![0u32; bright.len()];
        gfx::scale_into(&mut dim, &bright, DIM);
        let shot = Shot { image: img.clone(), bright, dim, w, h, origin: (0, 0), monitors: vec![(0, 0, w, h, 1.25)] };
        let text = Text::load();
        let s = 1.25;
        let mut buf = shot.dim.clone();
        let mut fr = Frame { buf: &mut buf[..], w, h };
        let sel = (260, 160, 720, 400);
        let crop = image::imageops::crop_imm(&img, 260, 160, 720, 400).to_image();
        let mut pm = Pixmap::from_vec(crop.into_raw(), IntSize::from_wh(720, 400).unwrap()).unwrap();
        for sh in [
            Shape { tool: Tool::Arrow, color: PALETTE[0], width: 5.0, pts: vec![(80.0, 330.0), (300.0, 120.0)] },
            Shape { tool: Tool::Rect, color: PALETTE[1], width: 4.0, pts: vec![(330.0, 60.0), (560.0, 170.0)] },
            Shape { tool: Tool::Ellipse, color: PALETTE[4], width: 4.0, pts: vec![(420.0, 230.0), (640.0, 360.0)] },
            Shape { tool: Tool::Marker, color: PALETTE[2], width: 5.0, pts: vec![(70.0, 40.0), (200.0, 40.0), (280.0, 42.0)] },
            Shape { tool: Tool::Pen, color: PALETTE[3], width: 3.0, pts: (0..40).map(|i| (60.0 + i as f32 * 6.0, 230.0 + (i as f32 * 0.4).sin() * 25.0)).collect() },
            Shape { tool: Tool::Line, color: PALETTE[5], width: 3.0, pts: vec![(40.0, 390.0), (360.0, 390.0)] },
        ] {
            sh.render(&mut pm);
        }
        fr.blit_opaque(&pm, sel.0, sel.1);
        draw_selection(&mut fr, sel, s, 1.0);
        size_pill(&mut fr, &text, &shot, sel, s, Some(5.0));
        let tb = Toolbar::layout(sel, (0, 0, w, h), s);
        let tpm = tb.render(Tool::Arrow, 0, Some(Btn::Tool(Tool::Rect))).unwrap();
        fr.blit_alpha(&tpm, tb.x - tb.margin, tb.y - tb.margin, 255);
        let panel = Panel::layout(sel, (0, 0, w, h), s, &config::default_targets());
        // Przykładowe ikonki dla dwóch pierwszych aplikacji (reszta: litera).
        let fake = |c: [u8; 3]| {
            let mut im = RgbaImage::new(64, 64);
            for (x, y, p) in im.enumerate_pixels_mut() {
                let (dx, dy) = (x as f32 - 31.5, y as f32 - 31.5);
                let inside = dx.abs() < 26.0 && dy.abs() < 26.0;
                *p = if inside { image::Rgba([c[0], c[1], c[2], 255]) } else { image::Rgba([0, 0, 0, 0]) };
                if inside && (dx * dx + dy * dy).sqrt() < 12.0 { *p = image::Rgba([255, 255, 255, 255]); }
            }
            crate::icons::to_pixmap(&im)
        };
        let icons_demo = vec![fake([0xD9, 0x77, 0x57]), fake([0x10, 0xA3, 0x7F]), None, None, None];
        let ppm = panel.render(Some(PanelBtn::Send(2)), &icons_demo).unwrap();
        fr.blit_alpha(&ppm, panel.x - panel.margin, panel.y - panel.margin, 255);
        for l in panel.labels(Some(PanelBtn::Send(2)), &icons_demo) {
            let x = match l.right { Some(r) => r - text.measure(&l.text, l.px), None => l.x };
            text.draw(&mut fr, &l.text, x, l.baseline, l.px, l.color, l.alpha);
        }
        pill(&mut fr, &text, t("Skopiowano do schowka"), 1100.0, 760.0, 14.0 * s, s, 255, true);
        let bar = ModeBar::layout((0, 0, w, h), s);
        let bpm = bar.render(SnipMode::Window, Some(BarBtn::Mode(SnipMode::Free))).unwrap();
        fr.blit_alpha(&bpm, bar.x - bar.margin, bar.y - bar.margin, 255);
        for (label, lx, base, active) in bar.labels(SnipMode::Window) {
            let col = if active { (0xFF, 0xFF, 0xFF) } else { (0xC8, 0xB8, 0xDA) };
            text.draw(&mut fr, label, lx, base, 13.5 * s, col, 255);
        }
        let hint = SnipMode::Window.hint();
        let hw = text.measure(hint, 13.0 * s) + 24.0 * s;
        pill(&mut fr, &text, hint, bar.x as f32 + (bar.w as f32 - hw) / 2.0, (bar.y + bar.h) as f32 + 10.0 * s, 13.0 * s, s, 230, false);
        let out: Vec<u8> = buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        image::RgbImage::from_raw(w as u32, h as u32, out).unwrap().save("/tmp/snapciach_preview.png").unwrap();
        let icon = platform::app_icon_rgba(256);
        RgbaImage::from_raw(256, 256, icon).unwrap().save("/tmp/snapciach_icon.png").unwrap();
    }
}

//! Rzeczy zależne od systemu: zrzut ekranu, pozycja kursora, ikona w zasobniku.

use image::RgbaImage;

/// Monitor we współrzędnych zrzutu: (x, y, szer, wys, skala DPI).
pub type MonitorRect = (i32, i32, i32, i32, f32);

pub struct Capture {
    pub image: RgbaImage,
    /// Lewy górny róg wirtualnego pulpitu (może być ujemny).
    pub origin: (i32, i32),
    pub monitors: Vec<MonitorRect>,
}

#[cfg(windows)]
pub fn capture() -> Result<Capture, String> {
    use xcap::Monitor;
    let list = Monitor::all().map_err(|e| e.to_string())?;
    let mut caps = Vec::with_capacity(list.len());
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for m in &list {
        let x = m.x().map_err(|e| e.to_string())?;
        let y = m.y().map_err(|e| e.to_string())?;
        let scale = m.scale_factor().unwrap_or(1.0);
        let img = m.capture_image().map_err(|e| e.to_string())?;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + img.width() as i32);
        max_y = max_y.max(y + img.height() as i32);
        caps.push((x, y, scale, img));
    }
    if caps.is_empty() {
        return Err("Nie znaleziono monitorów".into());
    }
    let monitors = caps
        .iter()
        .map(|(x, y, s, img)| (x - min_x, y - min_y, img.width() as i32, img.height() as i32, *s))
        .collect();
    let image = if caps.len() == 1 {
        caps.pop().unwrap().3
    } else {
        let mut canvas = RgbaImage::new((max_x - min_x) as u32, (max_y - min_y) as u32);
        for (x, y, _, img) in &caps {
            image::imageops::replace(&mut canvas, img, (x - min_x) as i64, (y - min_y) as i64);
        }
        canvas
    };
    Ok(Capture { image, origin: (min_x, min_y), monitors })
}

#[cfg(not(windows))]
pub fn capture() -> Result<Capture, String> {
    Err("SnapCiach na razie robi zrzuty tylko w Windows".into())
}

/// Pozycja kursora na pulpicie (piksele fizyczne).
#[cfg(any(windows, feature = "wincheck"))]
pub fn cursor_pos() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}

#[cfg(not(any(windows, feature = "wincheck")))]
pub fn cursor_pos() -> Option<(i32, i32)> {
    None
}

/// Otwiera folder w Eksploratorze.
pub fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Otwiera plik w domyślnej aplikacji (np. przeglądarka zdjęć).
pub fn open_file_default(path: &std::path::Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Pokazuje plik zaznaczony w Eksploratorze.
pub fn show_in_folder(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(windows))]
    if let Some(dir) = path.parent() {
        open_folder(dir);
    }
}

/// Otwiera adres (np. ms-settings:…).
pub fn open_uri(uri: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(uri).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(uri).spawn();
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Ikona aplikacji 32×32: fioletowo-czerwony kafelek z narożnikami wycinka.
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    use crate::theme::*;
    use tiny_skia::*;
    let mut pm = Pixmap::new(size, size).unwrap();
    let s = size as f32 / 32.0;
    if let Some(p) = crate::gfx::rounded_rect_path(1.0 * s, 1.0 * s, 30.0 * s, 30.0 * s, 7.0 * s) {
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(32.0 * s, 32.0 * s),
            vec![
                GradientStop::new(0.0, Color::from_rgba8(glow().0, glow().1, glow().2, 255)),
                GradientStop::new(1.0, Color::from_rgba8(accent().0, accent().1, accent().2, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint { shader, anti_alias: true, ..Default::default() };
            pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color_rgba8(255, 255, 255, 255);
    let st = Stroke { width: 2.6 * s, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    for (ax, ay, bx, by, cx, cy) in [
        (8.0, 13.0, 8.0, 8.0, 13.0, 8.0),
        (19.0, 8.0, 24.0, 8.0, 24.0, 13.0),
        (24.0, 19.0, 24.0, 24.0, 19.0, 24.0),
        (13.0, 24.0, 8.0, 24.0, 8.0, 19.0),
    ] {
        let mut pb = PathBuilder::new();
        pb.move_to(ax * s, ay * s);
        pb.line_to(bx * s, by * s);
        pb.line_to(cx * s, cy * s);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
        }
    }
    pm.take_demultiplied()
}

// ── Ikona w zasobniku (obok zegara) ──────────────────────────────────────────

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy)]
pub enum TrayAction {
    OpenWindow,
    Snip,
    OpenFolder,
    Settings,
    Quit,
}

#[cfg(windows)]
pub struct Tray {
    _icon: tray_icon::TrayIcon,
}

#[cfg(windows)]
pub fn create_tray(on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Option<Tray> {
    use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let on_action = std::sync::Arc::new(on_action);

    let open = MenuItem::new("Otwórz SnapCiach", true, None);
    let snip = MenuItem::new("Wytnij", true, None);
    let folder = MenuItem::new("Otwórz folder z wycinkami", true, None);
    let settings = MenuItem::new("Ustawienia", true, None);
    let version = MenuItem::new(format!("SnapCiach {}", crate::update::VERSION), false, None);
    let quit = MenuItem::new("Zamknij SnapCiach", true, None);
    let menu = Menu::new();
    let (sep1, sep2) = (PredefinedMenuItem::separator(), PredefinedMenuItem::separator());
    let items: [&dyn IsMenuItem; 8] = [&open, &snip, &folder, &settings, &sep1, &version, &sep2, &quit];
    menu.append_items(&items).ok()?;

    let (snip_id, folder_id, quit_id) = (snip.id().clone(), folder.id().clone(), quit.id().clone());
    let settings_id = settings.id().clone();
    let open_id = open.id().clone();
    // Klik lewym przyciskiem w ikonę = otwórz okno SnapCiach.
    let on_click = on_action.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            on_click(TrayAction::OpenWindow);
        }
    }));
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if e.id == open_id {
            on_action(TrayAction::OpenWindow);
        } else if e.id == snip_id {
            on_action(TrayAction::Snip);
        } else if e.id == folder_id {
            on_action(TrayAction::OpenFolder);
        } else if e.id == settings_id {
            on_action(TrayAction::Settings);
        } else if e.id == quit_id {
            on_action(TrayAction::Quit);
        }
    })));

    let icon = Icon::from_rgba(app_icon_rgba(32), 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("SnapCiach")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(icon)
        .build()
        .ok()?;
    Some(Tray { _icon: tray })
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
pub fn create_tray(_on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Option<Tray> {
    None
}

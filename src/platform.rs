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

/// Ikona aplikacji (kafelek w stylu Glint/Fernnote), RGBA w podanym rozmiarze.
/// Źródło: assets/icon.png (generator: tools/ikona.py).
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    embedded_rgba(include_bytes!("../assets/icon.png"), size)
}

/// Ikona do zasobnika: sam świecący znak na przezroczystym tle (jak w Glint).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tray_icon_rgba(size: u32) -> Vec<u8> {
    embedded_rgba(include_bytes!("../assets/tray.png"), size)
}

fn embedded_rgba(png: &[u8], size: u32) -> Vec<u8> {
    match image::load_from_memory(png) {
        Ok(img) => image::imageops::resize(&img.to_rgba8(), size, size, image::imageops::FilterType::Lanczos3).into_raw(),
        Err(_) => vec![0; (size * size * 4) as usize],
    }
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
    #[cfg(windows)]
    labels: Vec<(tray_icon::menu::MenuItem, &'static str)>,
}

impl Tray {
    /// Po zmianie języka: nowe napisy w menu przy zegarze.
    pub fn relabel(&self) {
        #[cfg(windows)]
        for (item, pl) in &self.labels {
            item.set_text(crate::i18n::t(pl));
        }
    }
}

#[cfg(windows)]
pub fn create_tray(on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Option<Tray> {
    use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let on_action = std::sync::Arc::new(on_action);

    let open = MenuItem::new(crate::i18n::t("Otwórz SnapCiach"), true, None);
    let snip = MenuItem::new(crate::i18n::t("Wytnij"), true, None);
    let folder = MenuItem::new(crate::i18n::t("Otwórz folder z wycinkami"), true, None);
    let settings = MenuItem::new(crate::i18n::t("Ustawienia"), true, None);
    let version = MenuItem::new(format!("SnapCiach {}", crate::update::VERSION), false, None);
    let quit = MenuItem::new(crate::i18n::t("Zamknij SnapCiach"), true, None);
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

    let icon = Icon::from_rgba(tray_icon_rgba(32), 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("SnapCiach")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(icon)
        .build()
        .ok()?;
    let labels = vec![
        (open, "Otwórz SnapCiach"),
        (snip, "Wytnij"),
        (folder, "Otwórz folder z wycinkami"),
        (settings, "Ustawienia"),
        (quit, "Zamknij SnapCiach"),
    ];
    Some(Tray { _icon: tray, labels })
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
pub fn create_tray(_on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Option<Tray> {
    None
}

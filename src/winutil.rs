//! Drobne funkcje Windows: okna pod kursorem (tryb „Okno”), autostart w rejestrze,
//! przywracanie już otwartego okna SnapCiach.

/// Prostokąt okna w pikselach ekranu: (x, y, szer, wys).
pub type WinRect = (i32, i32, i32, i32);

#[cfg(any(windows, feature = "wincheck"))]
mod imp {
    use super::WinRect;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowTextW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, SW_RESTORE, SW_SHOW, WS_EX_TOOLWINDOW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let list = &mut *(lparam as *mut Vec<WinRect>);
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            if (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW != 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked != 0 {
                return 1;
            }
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let ok = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut r as *mut RECT as *mut _,
                std::mem::size_of::<RECT>() as u32,
            );
            if ok != 0 {
                GetWindowRect(hwnd, &mut r);
            }
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w > 8 && h > 8 {
                list.push((r.left, r.top, w, h));
            }
            1
        }
    }

    /// Widoczne okna od najwyższego (na wierzchu) do najniższego.
    pub fn window_rects() -> Vec<WinRect> {
        let mut list: Vec<WinRect> = Vec::new();
        unsafe {
            EnumWindows(Some(collect), &mut list as *mut Vec<WinRect> as LPARAM);
        }
        list
    }

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_NAME: &str = "SnapCiach";

    pub fn is_autostart() -> bool {
        let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
        let mut size = 0u32;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
        }
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
        unsafe {
            if on {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let cmd = wide(&format!("\"{}\" --agent", exe.display()));
                let r = RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    cmd.as_ptr() as *const _,
                    (cmd.len() * 2) as u32,
                );
                if r != 0 {
                    return Err(format!("błąd rejestru {r}"));
                }
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
            }
        }
        Ok(())
    }

    fn exe_name(pid: u32) -> String {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 {
                return String::new();
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            full.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
        }
    }

    struct Find {
        title: String,
        exe: String,
        found: HWND,
    }

    unsafe extern "system" fn find_own(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let f = &mut *(lparam as *mut Find);
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 || String::from_utf16_lossy(&buf[..n as usize]) != f.title {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != std::process::id() && exe_name(pid) == f.exe {
                f.found = hwnd;
                return 0;
            }
            1
        }
    }

    /// Przywraca i pokazuje okno SnapCiach o danym tytule (tylko z naszego programu,
    /// nie np. folder „SnapCiach” w Eksploratorze). Zwraca false, jeśli go nie ma.
    pub fn focus_window(title: &str) -> bool {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .unwrap_or_else(|| "snapciach.exe".into());
        let mut f = Find { title: title.to_string(), exe, found: std::ptr::null_mut() };
        unsafe {
            EnumWindows(Some(find_own), &mut f as *mut Find as LPARAM);
            let h = f.found;
            if h.is_null() {
                return false;
            }
            ShowWindow(h, SW_SHOW);
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
            true
        }
    }

    struct FindMine {
        title: String,
        found: HWND,
    }

    unsafe extern "system" fn find_mine(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let f = &mut *(lparam as *mut FindMine);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != std::process::id() {
                return 1;
            }
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == f.title {
                f.found = hwnd;
                return 0;
            }
            1
        }
    }

    /// Okno bez paska systemowego: zaokrąglone rogi Windows 11 i cienka obwódka w kolorze motywu.
    pub fn style_own_window(title: &str, border: (u8, u8, u8)) -> bool {
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
        let mut f = FindMine { title: title.to_string(), found: std::ptr::null_mut() };
        unsafe {
            EnumWindows(Some(find_mine), &mut f as *mut FindMine as LPARAM);
            if f.found.is_null() {
                return false;
            }
            let round: i32 = DWMWCP_ROUND;
            DwmSetWindowAttribute(f.found, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const i32 as *const _, 4);
            let dark: i32 = 1;
            DwmSetWindowAttribute(f.found, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as *const _, 4);
            let color: u32 = border.0 as u32 | (border.1 as u32) << 8 | (border.2 as u32) << 16; // COLORREF = 0x00BBGGRR
            DwmSetWindowAttribute(f.found, DWMWA_BORDER_COLOR as u32, &color as *const u32 as *const _, 4);
        }
        true
    }

    /// Po nowej wersji: każ Windows odświeżyć ikony (przypięte na pasku zadań, menu Start).
    /// Windows trzyma je w pamięci podręcznej i sam nie zauważa, że plik programu się zmienił.
    pub fn refresh_shell_icons() {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new("ie4uinit.exe").arg("-show").creation_flags(CREATE_NO_WINDOW).spawn();
        }
    }

    /// Wersja 0.2.0 dodawała skrót do folderu Autostart (otwierałby teraz okno przy starcie).
    /// Zamieniamy go na wpis w rejestrze, który uruchamia tylko program w tle.
    pub fn migrate_autostart() {
        if let Some(cfg) = dirs::config_dir() {
            let lnk = cfg.join("Microsoft\\Windows\\Start Menu\\Programs\\Startup\\SnapCiach.lnk");
            if lnk.exists() && std::fs::remove_file(&lnk).is_ok() {
                let _ = set_autostart(true);
            }
        }
    }
}

#[cfg(not(any(windows, feature = "wincheck")))]
mod imp {
    use super::WinRect;
    pub fn window_rects() -> Vec<WinRect> {
        Vec::new()
    }
    pub fn is_autostart() -> bool {
        false
    }
    pub fn set_autostart(_on: bool) -> Result<(), String> {
        Err("tylko Windows".into())
    }
    pub fn focus_window(_title: &str) -> bool {
        false
    }
    pub fn migrate_autostart() {}
    pub fn refresh_shell_icons() {}
    pub fn style_own_window(_title: &str, _border: (u8, u8, u8)) -> bool {
        true
    }
}

pub use imp::*;

/// Raz po każdej nowej wersji odświeża ikony w Windows (pasek zadań, menu Start).
pub fn refresh_icons_after_update() {
    let marker = crate::config::data_dir().join("ikona.wersja");
    let ver = crate::update::VERSION;
    if std::fs::read_to_string(&marker).is_ok_and(|v| v.trim() == ver) {
        return;
    }
    refresh_shell_icons();
    let _ = std::fs::create_dir_all(crate::config::data_dir());
    let _ = std::fs::write(&marker, ver);
}

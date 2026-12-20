//! „Wyślij do”: znajduje okno aplikacji, przełącza na nie i wkleja wycinek (Ctrl+V).
//! Enter naciskasz sam — nic nie wysyła się bez Ciebie.

use crate::config::AppTarget;

#[cfg(any(windows, feature = "wincheck"))]
mod win {
    use super::AppTarget;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU, VK_V,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetForegroundWindow, ShowWindow, GW_OWNER, SW_RESTORE,
    };

    const BROWSERS: &[&str] = &[
        "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "opera_gx.exe", "brave.exe", "vivaldi.exe",
        "arc.exe", "zen.exe", "librewolf.exe", "yandex.exe",
    ];

    struct Win {
        hwnd: usize,
        title: String,
        exe: String,
    }

    fn exe_of(hwnd: HWND) -> String {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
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

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let list = &mut *(lparam as *mut Vec<Win>);
            if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..n as usize]);
            list.push(Win { hwnd: hwnd as usize, title, exe: exe_of(hwnd) });
            1
        }
    }

    fn windows() -> Vec<Win> {
        let mut list: Vec<Win> = Vec::new();
        unsafe {
            EnumWindows(Some(collect), &mut list as *mut Vec<Win> as LPARAM);
        }
        list
    }

    /// Najpierw program (np. Discord.exe), potem karta w przeglądarce z pasującym tytułem.
    fn find(t: &AppTarget) -> Option<usize> {
        let wins = windows();
        let exes: Vec<String> = t.exe.iter().map(|e| e.to_lowercase()).collect();
        if let Some(w) = wins.iter().find(|w| exes.contains(&w.exe)) {
            return Some(w.hwnd);
        }
        let titles: Vec<String> = t.title.iter().map(|s| s.to_lowercase()).collect();
        wins.iter()
            .filter(|w| BROWSERS.contains(&w.exe.as_str()))
            .find(|w| {
                let tl = w.title.to_lowercase();
                titles.iter().any(|k| tl.contains(k))
            })
            .map(|w| w.hwnd)
    }

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn send(keys: &[INPUT]) {
        unsafe {
            SendInput(keys.len() as u32, keys.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn activate(hwnd: usize) -> bool {
        let h = hwnd as HWND;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            if SetForegroundWindow(h) == 0 {
                // Sztuczka: krótkie Alt odblokowuje zmianę aktywnego okna.
                send(&[key(VK_MENU, false), key(VK_MENU, true)]);
                SetForegroundWindow(h);
            }
            // Poczekaj, aż okno faktycznie stanie się aktywne.
            let t0 = Instant::now();
            while GetForegroundWindow() != h && t0.elapsed() < Duration::from_millis(800) {
                std::thread::sleep(Duration::from_millis(20));
            }
            GetForegroundWindow() == h
        }
    }

    fn paste() {
        send(&[key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)]);
    }

    pub fn send_to(t: &AppTarget) -> Result<(), String> {
        let hwnd = match find(t) {
            Some(h) => h,
            None => {
                if t.open.is_empty() {
                    return Err(crate::i18n::tf("{} nie jest uruchomiony", &[&t.name]));
                }
                let _ = std::process::Command::new("explorer").arg(&t.open).spawn();
                // Czekamy, aż okno/karta się pojawi (maks. ~10 s).
                let t0 = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(400));
                    if let Some(h) = find(t) {
                        std::thread::sleep(Duration::from_millis(1500)); // strona musi się załadować
                        break h;
                    }
                    if t0.elapsed() > Duration::from_secs(10) {
                        return Err(crate::i18n::tf("Nie znalazłem okna {} — wklej ręcznie Ctrl+V", &[&t.name]));
                    }
                }
            }
        };
        if !activate(hwnd) {
            return Err(crate::i18n::tf("Nie udało się przełączyć na {}", &[&t.name]));
        }
        std::thread::sleep(Duration::from_millis(250));
        paste();
        Ok(())
    }
}

/// Przełącza na aplikację i wkleja ze schowka (schowek musi już mieć wycinek).
pub fn send_to(target: &AppTarget) -> Result<(), String> {
    #[cfg(any(windows, feature = "wincheck"))]
    return win::send_to(target);
    #[cfg(not(any(windows, feature = "wincheck")))]
    return Err(crate::i18n::tf("Wysyłanie do {} działa tylko w Windows", &[&target.name]));
}

//! Prawdziwe ikonki aplikacji z „Wyślij do” — wyciągane z plików .exe na komputerze
//! i zapisywane jako PNG w %LOCALAPPDATA%\SnapCiach\ikony (okno i nakładka czytają z tej pamięci).
//! Gdy programu nie ma (np. ChatGPT w przeglądarce), rysujemy kolorowe kółko z literą.

use crate::config::AppTarget;
use image::RgbaImage;
use std::path::PathBuf;

pub const ICON_SIZE: u32 = 64;

pub fn icon_dir() -> PathBuf {
    crate::config::data_dir().join("ikony")
}

pub fn icon_path(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    icon_dir().join(format!("{safe}.png"))
}

/// Ikonka aplikacji: własny obrazek (jeśli ustawiony), inaczej ikonka znaleziona w programie.
pub fn load(app: &AppTarget) -> Option<RgbaImage> {
    if !app.image.trim().is_empty() {
        if let Ok(img) = image::open(app.image.trim()) {
            return Some(img.to_rgba8());
        }
    }
    image::open(icon_path(&app.name)).ok().map(|i| i.to_rgba8())
}

/// Dodaje własny obrazek: przycina do kwadratu (środek), zmniejsza do 128×128
/// i zapisuje w %LOCALAPPDATA%\SnapCiach\ikony\wlasne. Zwraca ścieżkę do zapisania w ustawieniach.
pub fn import_image(src: &std::path::Path, app_name: &str) -> Result<PathBuf, String> {
    let img = image::open(src).map_err(|e| crate::i18n::tf("nie da się otworzyć obrazka: {}", &[&e]))?.to_rgba8();
    let side = img.width().min(img.height()).max(1);
    let x = (img.width() - side) / 2;
    let y = (img.height() - side) / 2;
    let sq = image::imageops::crop_imm(&img, x, y, side, side).to_image();
    let out = image::imageops::resize(&sq, 128, 128, image::imageops::FilterType::Lanczos3);
    let dir = icon_dir().join("wlasne");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = app_name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = dir.join(format!("{safe}_{stamp}.png"));
    out.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Szuka ikonek dla aplikacji, które ich jeszcze nie mają (albo dla wszystkich, gdy `force`).
pub fn refresh(apps: &[AppTarget], force: bool) {
    let _ = std::fs::create_dir_all(icon_dir());
    for a in apps {
        let path = icon_path(&a.name);
        if path.exists() && !force {
            continue;
        }
        if let Some(img) = imp::find_icon(a) {
            let _ = img.save(&path);
        }
    }
}

#[cfg(any(windows, feature = "wincheck"))]
mod imp {
    use super::{AppTarget, ICON_SIZE};
    use image::RgbaImage;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Pełne ścieżki działających programów o podanych nazwach plików.
    fn running_paths(exes: &[String]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return out;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
                if exes.contains(&name) {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                    if !h.is_null() {
                        let mut buf = [0u16; 1024];
                        let mut n = buf.len() as u32;
                        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n) != 0 {
                            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])));
                        }
                        CloseHandle(h);
                    }
                }
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    /// Ścieżka z rejestru „App Paths” (programy zarejestrowane w Windows).
    fn app_path(exe: &str) -> Option<PathBuf> {
        let key = wide(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe}"));
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut buf = [0u16; 1024];
            let mut size = (buf.len() * 2) as u32;
            let r = unsafe {
                RegGetValueW(root, key.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut size)
            };
            if r == 0 {
                let n = (size as usize / 2).saturating_sub(1);
                let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim_matches('"'));
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Typowe miejsca instalacji (np. Discord w %LOCALAPPDATA%\Discord\app-*).
    fn known_paths(exe: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let local = dirs::data_local_dir().unwrap_or_default();
        let roots = [
            local.clone(),
            local.join("Programs"),
            PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())),
            PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into())),
        ];
        let stem = exe.trim_end_matches(".exe");
        for root in roots {
            let Ok(rd) = std::fs::read_dir(&root) else { continue };
            for d in rd.flatten() {
                let dn = d.file_name().to_string_lossy().to_lowercase();
                if !(dn.contains(stem) || stem.contains(dn.as_str()) || dn.contains("anthropic")) {
                    continue;
                }
                let dir = d.path();
                out.push(dir.join(exe));
                // Discord / aplikacje Squirrel: app-1.0.9xxx\Discord.exe
                if let Ok(sub) = std::fs::read_dir(&dir) {
                    let mut apps: Vec<PathBuf> = sub
                        .flatten()
                        .filter(|s| s.file_name().to_string_lossy().starts_with("app-"))
                        .map(|s| s.path().join(exe))
                        .collect();
                    apps.sort();
                    out.extend(apps.into_iter().rev());
                }
            }
        }
        out.into_iter().filter(|p| p.exists()).collect()
    }

    fn extract(path: &Path) -> Option<RgbaImage> {
        let w = wide(&path.display().to_string());
        let mut hicon: HICON = std::ptr::null_mut();
        let mut id = 0u32;
        let s = ICON_SIZE as i32;
        let n = unsafe { PrivateExtractIconsW(w.as_ptr(), 0, s, s, &mut hicon, &mut id, 1, 0) };
        if n == 0 || n == u32::MAX || hicon.is_null() {
            return None;
        }
        let img = unsafe { icon_to_rgba(hicon) };
        unsafe {
            DestroyIcon(hicon);
        }
        img
    }

    unsafe fn icon_to_rgba(hicon: HICON) -> Option<RgbaImage> {
        unsafe {
            let mut info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(hicon, &mut info) == 0 {
                return None;
            }
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let s = ICON_SIZE as i32;
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s,
                biHeight: -s, // od góry do dołu
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (s * s * 4) as usize];
            let got = GetDIBits(dc, info.hbmColor, 0, s as u32, px.as_mut_ptr() as *mut _, &mut bmi, DIB_RGB_COLORS);
            // Stare ikony bez kanału alfa: przezroczystość z maski.
            let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
            if got > 0 && !has_alpha && !info.hbmMask.is_null() {
                let mut mask = vec![0u8; (s * s * 4) as usize];
                if GetDIBits(dc, info.hbmMask, 0, s as u32, mask.as_mut_ptr() as *mut _, &mut bmi, DIB_RGB_COLORS) > 0 {
                    for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                        p[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                }
            }
            DeleteDC(dc);
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor as _);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask as _);
            }
            if got == 0 {
                return None;
            }
            for p in px.chunks_exact_mut(4) {
                p.swap(0, 2); // BGRA → RGBA
            }
            RgbaImage::from_raw(ICON_SIZE, ICON_SIZE, px)
        }
    }

    pub fn find_icon(a: &AppTarget) -> Option<RgbaImage> {
        let exes: Vec<String> = a.exe.iter().map(|e| e.to_lowercase()).collect();
        let mut candidates = running_paths(&exes);
        for e in &exes {
            candidates.extend(app_path(e));
            candidates.extend(known_paths(e));
        }
        candidates.iter().find_map(|p| extract(p))
    }
}

#[cfg(not(any(windows, feature = "wincheck")))]
mod imp {
    use super::AppTarget;
    pub fn find_icon(_a: &AppTarget) -> Option<image::RgbaImage> {
        None
    }
}

/// RgbaImage → premultiplied Pixmap (do rysowania w nakładce).
pub fn to_pixmap(img: &RgbaImage) -> Option<tiny_skia::Pixmap> {
    let mut data = img.as_raw().clone();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    tiny_skia::Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(img.width(), img.height())?)
}

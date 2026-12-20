//! Ciche aktualizacje z GitHub Releases + pilnowanie, żeby działała tylko jedna kopia programu.
//!
//! Adres repozytorium jest wpisywany przy budowaniu na GitHubie (zmienna SNAPCIACH_REPO,
//! np. "twoj-login/SnapCiach"). Wersja zbudowana lokalnie bez tej zmiennej nie aktualizuje się.

use crate::i18n::t;
use serde::Deserialize;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: Option<&str> = option_env!("SNAPCIACH_REPO");
/// Nazwa pliku programu w wydaniu na GitHubie.
const ASSET: &str = "snapciach.exe";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Dostępna nowa wersja (do pokazania w oknie).
#[derive(Debug, Clone)]
pub struct Available {
    pub version: String,
    pub notes: String,
}

fn parse_ver(s: &str) -> (u32, u32, u32) {
    let mut it = s.trim().trim_start_matches(['v', 'V']).split(['.', '-']).map(|p| p.parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    parse_ver(remote) > parse_ver(local)
}

/// Klient HTTP z certyfikatami systemu Windows (działa też z antywirusami, które
/// sprawdzają połączenia, i z firmowymi serwerami pośredniczącymi).
fn http() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).tls_config(tls).build().into()
}

fn latest_release(agent: &ureq::Agent) -> Result<Option<Release>, String> {
    let Some(repo) = REPO.filter(|r| !r.is_empty()) else { return Ok(None) };
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let rel: Release = agent
        .get(&url)
        .header("User-Agent", "SnapCiach-updater")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, VERSION) {
        return Ok(None);
    }
    if !rel.assets.iter().any(|a| a.name.eq_ignore_ascii_case(ASSET)) {
        return Ok(None); // wydanie jeszcze się buduje
    }
    Ok(Some(rel))
}

/// Tylko sprawdza, czy jest nowsza wersja (nic nie pobiera).
pub fn check() -> Result<Option<Available>, String> {
    if REPO.is_none() {
        return Err(t("ta wersja nie ma włączonych aktualizacji").into());
    }
    Ok(latest_release(&http())?.map(|r| Available {
        version: r.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: r.body.unwrap_or_default().trim().to_string(),
    }))
}

/// Sprawdza GitHuba; jeśli jest nowsza wersja, pobiera ją i podmienia plik programu.
/// Zwraca numer nowej wersji (zadziała po ponownym uruchomieniu).
pub fn check_and_install() -> Result<Option<String>, String> {
    let agent = http();
    let Some(rel) = latest_release(&agent)? else { return Ok(None) };
    let asset = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(ASSET)).ok_or("w wydaniu brakuje snapciach.exe")?;
    let bytes = agent
        .get(&asset.browser_download_url)
        .header("User-Agent", "SnapCiach-updater")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(200 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    // Plik .exe zaczyna się od „MZ” — prosta ochrona przed pobraniem strony z błędem.
    if bytes.len() < 100_000 || &bytes[..2] != b"MZ" {
        return Err("pobrany plik nie wygląda na program".into());
    }
    let tmp = std::env::temp_dir().join(format!("snapciach-{}.exe", rel.tag_name.trim_start_matches('v')));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    let res = self_replace::self_replace(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    res.map(|_| Some(rel.tag_name.trim_start_matches(['v', 'V']).to_string()))
}

/// Otwiera okno ponownie (nowa wersja). Stare okno powinno zaraz się zamknąć.
pub fn restart_window() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--restart").spawn();
    }
}

/// Uruchamia nową kopię programu (po aktualizacji). Wywołujący powinien zaraz się zamknąć.
pub fn restart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--updated").spawn();
    }
}

// ── Jedna kopia programu ─────────────────────────────────────────────────────

pub struct SingleInstance {
    #[cfg(any(windows, feature = "wincheck"))]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

impl SingleInstance {
    /// Zwraca None, jeśli SnapCiach już działa. `wait` = poczekaj, aż stara kopia się zamknie
    /// (używane po aktualizacji).
    #[cfg(any(windows, feature = "wincheck"))]
    pub fn acquire(id: &str, wait: bool) -> Option<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = format!("Local\\{id}\0").encode_utf16().collect();
        let tries = if wait { 40 } else { 1 };
        for _ in 0..tries {
            unsafe {
                let h = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
                if !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(Self { handle: h });
                }
                if !h.is_null() {
                    CloseHandle(h);
                }
            }
            if wait {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        None
    }

    #[cfg(not(any(windows, feature = "wincheck")))]
    pub fn acquire(_id: &str, _wait: bool) -> Option<Self> {
        Some(Self {})
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        #[cfg(any(windows, feature = "wincheck"))]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("v0.3.0", "0.2.9"));
        assert!(super::is_newer("v1.0.0", "0.9.9"));
        assert!(!super::is_newer("v0.2.0", "0.2.0"));
        assert!(!super::is_newer("v0.1.5", "0.2.0"));
    }
}

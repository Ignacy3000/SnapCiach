//! Ustawienia w %APPDATA%\SnapCiach\config.json — tam można dopisać własne aplikacje.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Aplikacja, do której SnapCiach wkleja wycinek (Enter naciskasz sam).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppTarget {
    /// Nazwa na przycisku.
    pub name: String,
    /// Nazwy plików programu (np. "discord.exe") — szukane w pierwszej kolejności.
    #[serde(default)]
    pub exe: Vec<String>,
    /// Fragmenty tytułu karty w przeglądarce (np. "ChatGPT").
    #[serde(default)]
    pub title: Vec<String>,
    /// Co otworzyć, gdy aplikacja nie jest uruchomiona (adres strony albo np. "discord://").
    #[serde(default)]
    pub open: String,
    /// Kolor kropki przy nazwie (R, G, B).
    #[serde(default = "default_dot")]
    pub color: [u8; 3],
    /// Własny obrazek (ścieżka do PNG w %LOCALAPPDATA%\SnapCiach\ikony\wlasne). Puste = ikonka programu.
    #[serde(default)]
    pub image: String,
}

fn default_dot() -> [u8; 3] {
    [0xC4, 0x2B, 0x4A]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Kopiuj do schowka od razu po zaznaczeniu (i po każdym rysunku).
    #[serde(default = "yes")]
    pub auto_copy: bool,
    /// Ciche aktualizacje z GitHuba.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// Folder na wycinki (puste = Obrazy\SnapCiach).
    #[serde(default)]
    pub save_dir: String,
    /// Zapisuj każdy wycinek do folderu automatycznie.
    #[serde(default)]
    pub auto_save: bool,
    /// Skróty globalne, np. "PrintScreen", "alt+shift+KeyS", "ctrl+shift+KeyX".
    #[serde(default = "default_hotkeys")]
    pub hotkeys: Vec<String>,
    /// Ostatni tryb wycinania: rect / window / screen / free.
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Dźwięki interfejsu.
    #[serde(default = "yes")]
    pub sounds: bool,
    /// Motyw kolorów (nazwa z theme::THEMES).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Ekran powitalny Flint Studio przy otwieraniu okna.
    #[serde(default = "yes")]
    pub splash: bool,
    /// Język interfejsu: "pl" albo "en".
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Aplikacje w panelu „Wyślij do”.
    #[serde(default = "default_targets")]
    pub apps: Vec<AppTarget>,
}

fn yes() -> bool {
    true
}

pub fn default_hotkeys() -> Vec<String> {
    vec!["PrintScreen".into(), "alt+shift+KeyS".into()]
}

fn default_mode() -> String {
    "rect".into()
}

fn default_lang() -> String {
    "pl".into()
}

fn default_theme() -> String {
    "ferrnote".into()
}

fn t(name: &str, exe: &[&str], title: &[&str], open: &str, color: [u8; 3]) -> AppTarget {
    AppTarget {
        name: name.into(),
        exe: exe.iter().map(|s| s.to_string()).collect(),
        title: title.iter().map(|s| s.to_string()).collect(),
        open: open.into(),
        color,
        image: String::new(),
    }
}

pub fn default_targets() -> Vec<AppTarget> {
    vec![
        t("Claude", &["claude.exe"], &["Claude"], "https://claude.ai/new", [0xD9, 0x77, 0x57]),
        t("ChatGPT", &["chatgpt.exe"], &["ChatGPT"], "https://chatgpt.com", [0x10, 0xA3, 0x7F]),
        t("Discord", &["discord.exe", "discordptb.exe", "discordcanary.exe"], &["Discord"], "discord://", [0x58, 0x65, 0xF2]),
        t("Messenger", &["messenger.exe"], &["Messenger"], "https://www.messenger.com", [0xA3, 0x3B, 0xF2]),
        t("WhatsApp", &["whatsapp.exe", "whatsapp.root.exe"], &["WhatsApp"], "whatsapp://", [0x25, 0xD3, 0x66]),
    ]
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_copy: true,
            auto_update: true,
            save_dir: String::new(),
            auto_save: false,
            hotkeys: default_hotkeys(),
            mode: default_mode(),
            theme: default_theme(),
            lang: default_lang(),
            splash: true,
            sounds: true,
            apps: default_targets(),
        }
    }
}

/// Folder z danymi programu: %LOCALAPPDATA%\SnapCiach.
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("SnapCiach")
}

/// Historia ostatnich wycinków (pokazywana w oknie).
pub fn history_dir() -> PathBuf {
    data_dir().join("historia")
}

pub const HISTORY_LIMIT: usize = 40;

pub fn config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("SnapCiach").join("config.json")
}

impl Config {
    /// Wczytuje ustawienia; jeśli pliku nie ma, tworzy go z domyślnymi wartościami.
    pub fn load() -> Self {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                eprintln!("Błąd w {}: {e} — używam domyślnych", path.display());
                Config::default()
            }),
            Err(_) => {
                let c = Config::default();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Ok(s) = serde_json::to_string_pretty(&c) {
                    let _ = std::fs::write(&path, s);
                }
                c
            }
        }
    }

    /// Zapisuje ustawienia na dysk.
    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, s).map_err(|e| e.to_string())
    }

    pub fn save_dir(&self) -> PathBuf {
        if !self.save_dir.trim().is_empty() {
            return PathBuf::from(self.save_dir.trim());
        }
        dirs::picture_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from(".")).join("SnapCiach")
    }
}

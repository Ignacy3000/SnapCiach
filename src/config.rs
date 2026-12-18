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
    /// Aplikacje w panelu „Wyślij do”.
    #[serde(default = "default_targets")]
    pub apps: Vec<AppTarget>,
}

fn yes() -> bool {
    true
}

fn t(name: &str, exe: &[&str], title: &[&str], open: &str, color: [u8; 3]) -> AppTarget {
    AppTarget {
        name: name.into(),
        exe: exe.iter().map(|s| s.to_string()).collect(),
        title: title.iter().map(|s| s.to_string()).collect(),
        open: open.into(),
        color,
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
        Self { auto_copy: true, auto_update: true, save_dir: String::new(), apps: default_targets() }
    }
}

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

    pub fn save_dir(&self) -> PathBuf {
        if !self.save_dir.trim().is_empty() {
            return PathBuf::from(self.save_dir.trim());
        }
        dirs::picture_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from(".")).join("SnapCiach")
    }
}

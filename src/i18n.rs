//! Tłumaczenie interfejsu: polski (domyślnie) albo angielski.
//! W kodzie teksty są po polsku; `t("…")` zwraca wersję angielską, gdy wybrano English.
//! Teksty z wartościami: `tf("Wersja {}", &[&v])` — `{}` zastępowane po kolei.

use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

/// "pl" albo "en".
pub fn set_lang(lang: &str) {
    EN.store(lang.trim().eq_ignore_ascii_case("en"), Ordering::Relaxed);
}

pub fn is_en() -> bool {
    EN.load(Ordering::Relaxed)
}

/// Tekst w wybranym języku.
pub fn t(pl: &'static str) -> &'static str {
    if !is_en() {
        return pl;
    }
    en(pl).unwrap_or(pl)
}

/// Tekst z wartościami: każde `{}` w szablonie zastępowane kolejną wartością.
pub fn tf(pl: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let tpl = t(pl);
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut it = args.iter();
    let mut rest = tpl;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        match it.next() {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str("{}"),
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

fn en(pl: &str) -> Option<&'static str> {
    Some(match pl {
        // ── Menu i nagłówki
        "Wycinki" => "Snips",
        "Wyślij do" => "Send to",
        "Ustawienia" => "Settings",
        "Wytnij" => "Snip",
        "Wycinam…" => "Snipping…",
        "Dzień dobry" => "Good morning",
        "Miłego popołudnia" => "Good afternoon",
        "Dobry wieczór" => "Good evening",
        "lub" => "or",
        "brak" => "none",
        "Kliknij, żeby wyciąć" => "Click to snip",
        "Wytnij  ·  {}" => "Snip  ·  {}",
        "Skrót: {}" => "Shortcut: {}",
        "{} · skrót: {}" => "{} · shortcut: {}",
        "Zmiany zapisują się same" => "Changes save automatically",
        "Aplikacje w panelu po zaznaczeniu — SnapCiach wkleja, Enter dajesz Ty" => "Apps in the panel after selecting — SnapCiach pastes, you press Enter",
        // ── Status i aktualizacje
        "Działa w tle · skróty aktywne" => "Running · shortcuts on",
        "Program w tle nie odpowiada" => "Background app is not responding",
        "Uruchamiam…" => "Starting…",
        "AKTUALIZACJE" => "UPDATES",
        "Masz najnowszą" => "You're up to date",
        "Wersja {}" => "Version {}",
        "Nie udało się" => "Something went wrong",
        "Sprawdzam po otwarciu okna" => "Checked when the window opens",
        "Sprawdź aktualizacje" => "Check for updates",
        "Sprawdzam" => "Checking",
        "Łączę się z GitHubem" => "Connecting to GitHub",
        "Nowa wersja {}" => "New version {}",
        "Gotowa do pobrania" => "Ready to download",
        "Zainstaluj" => "Install",
        "Ukryj zmiany" => "Hide changes",
        "Co nowego?" => "What's new?",
        "Instaluję…" => "Installing…",
        "Pobieram nową wersję" => "Downloading the new version",
        "Gotowe: {}" => "Done: {}",
        "Uruchom okno ponownie" => "Restart the window",
        "Uruchom ponownie" => "Restart",
        "Co nowego w {}" => "What's new in {}",
        "Poprawki i ulepszenia." => "Fixes and improvements.",
        "ta wersja nie ma włączonych aktualizacji" => "updates are not enabled in this build",
        // ── Wycinki
        "Ostatnie wycinki" => "Recent snips",
        "Skróty" => "Shortcuts",
        "Zmień skróty" => "Change shortcuts",
        "Po zaznaczeniu wybierz aplikację w panelu — wklei, Enter dajesz Ty." => "After selecting, pick an app in the panel — it pastes, you press Enter.",
        "Edytuj aplikacje" => "Edit apps",
        "Szybkie ustawienia" => "Quick settings",
        "Kopiuj od razu" => "Copy right away",
        "po zaznaczeniu obszaru" => "after selecting an area",
        "Dźwięki" => "Sounds",
        "kliknięcia i „ciach”" => "clicks and the “snip” sound",
        "Pusto i spokojnie" => "Nice and empty",
        "Kliknij „Wytnij” albo naciśnij {}" => "Click “Snip” or press {}",
        "Kopiuj" => "Copy",
        "Zapisz" => "Save",
        "Otwórz" => "Open",
        "Zapisz jako…" => "Save as…",
        "Pokaż w folderze" => "Show in folder",
        "Usuń" => "Delete",
        "Usunięto" => "Deleted",
        "Skopiowano do schowka" => "Copied to clipboard",
        "Nie udało się skopiować: {}" => "Couldn't copy: {}",
        "Zapisano" => "Saved",
        "Błąd zapisu: {}" => "Save error: {}",
        "Zapisz wycinek — SnapCiach" => "Save snip — SnapCiach",
        "Obraz PNG" => "PNG image",
        "Nie udało się wyciąć: {}" => "Couldn't snip: {}",
        "Wycinanie już trwa" => "Already snipping",
        "program w tle nie odpowiada" => "the background app is not responding",
        // ── Tryby
        "Prostokąt" => "Rectangle",
        "Okno" => "Window",
        "Cały ekran" => "Full screen",
        "Odręczny" => "Freeform",
        "Przeciągnij, aby zaznaczyć obszar  ·  Esc = anuluj" => "Drag to select an area  ·  Esc = cancel",
        "Kliknij okno  ·  Esc = anuluj" => "Click a window  ·  Esc = cancel",
        "Kliknij monitor  ·  Esc = anuluj" => "Click a monitor  ·  Esc = cancel",
        "Obrysuj kształt myszką  ·  Esc = anuluj" => "Draw a shape with the mouse  ·  Esc = cancel",
        // ── Wyślij do
        "Aplikacje" => "Apps",
        "Zmień" => "Change",
        "Wybierz własny obrazek" => "Choose your own image",
        "Zwiń" => "Collapse",
        "Szczegóły" => "Details",
        "Wyżej" => "Move up",
        "Obrazek" => "Image",
        "Wybierz obrazek…" => "Choose image…",
        "Usuń obrazek" => "Remove image",
        "teraz: ikonka programu" => "now: the app's icon",
        "Kolor" => "Color",
        "Program" => "Program",
        "np. discord.exe" => "e.g. discord.exe",
        "Tytuł karty" => "Tab title",
        "np. Discord" => "e.g. Discord",
        "Gdy zamknięta" => "When closed",
        "adres strony albo discord://" => "web address or discord://",
        "Wybierz obrazek dla aplikacji — SnapCiach" => "Choose an image for the app — SnapCiach",
        "Obrazy" => "Images",
        "Dodano obrazek" => "Image added",
        "+  Dodaj aplikację" => "+  Add app",
        "Nowa aplikacja" => "New app",
        "Odśwież ikonki" => "Refresh icons",
        "Przywróć domyślne" => "Restore defaults",
        // ── Ustawienia
        "Skróty klawiszowe" => "Keyboard shortcuts",
        "Główny skrót" => "Main shortcut",
        "Zapasowy skrót" => "Backup shortcut",
        "Kliknij i wciśnij nowy skrót" => "Click and press a new shortcut",
        "Naciśnij skrót…  (Esc = anuluj)" => "Press a shortcut…  (Esc = cancel)",
        "Dodaj Ctrl, Alt albo Shift" => "Add Ctrl, Alt or Shift",
        "Wyczyść" => "Clear",
        "PrtSc nie działa? Wyłącz go w ustawieniach Windows" => "PrtSc not working? Turn it off in Windows settings",
        "Skrót nie działa: {}" => "Shortcut doesn't work: {}",
        "Nie udało się zapisać: {}" => "Couldn't save: {}",
        "Zapis i schowek" => "Saving & clipboard",
        "po zaznaczeniu i po każdym rysunku" => "after selecting and after every drawing",
        "Zapisuj automatycznie" => "Save automatically",
        "każdy wycinek trafia do folderu" => "every snip goes to the folder",
        "Folder na wycinki" => "Snips folder",
        "Wybierz…" => "Browse…",
        "Wygląd i dźwięki" => "Look & sounds",
        "najechanie, kliknięcie, „ciach”" => "hover, click, “snip”",
        "Motyw" => "Theme",
        "Motyw: {}" => "Theme: {}",
        "Te same motywy co w Ferrnote — zmieniają też nakładkę do wycinania." => "The same themes as Ferrnote — they also change the snipping overlay.",
        "Ogólne" => "General",
        "Język" => "Language",
        "polski albo angielski" => "Polish or English",
        "Uruchamiaj z Windows" => "Start with Windows",
        "tylko program w tle, bez okna" => "only the background app, no window",
        "Nie udało się: {}" => "Failed: {}",
        "Ciche aktualizacje" => "Silent updates",
        "pobiera nowe wersje w tle" => "downloads new versions in the background",
        "Wyczyść historię" => "Clear history",
        "Historia wyczyszczona" => "History cleared",
        "Zamknij całkowicie" => "Quit completely",
        "Wyłącza też skróty i ikonę przy zegarze" => "Also turns off shortcuts and the tray icon",
        "Nie udało się otworzyć okna: {}\n\nSkróty dalej działają w tle." => "Couldn't open the window: {}\n\nShortcuts still work in the background.",
        "Część Flint Studio" => "Part of Flint Studio",
        "Ekran powitalny" => "Splash screen",
        "logo Flint Studio raz po włączeniu komputera" => "Flint Studio logo once after starting the PC",
        // ── Motywy
        "Las" => "Forest",
        "Zachód słońca" => "Sunset",
        "Wiśnia" => "Cherry",
        "Zorza" => "Aurora",
        "Grafit" => "Graphite",
        "Księżniczka" => "Princess",
        "Złoto" => "Gold",
        // ── Nakładka i panel
        "Wycinek" => "Snip",
        "wkleja — Enter naciskasz Ty" => "pastes — you press Enter",
        "Zapisano i skopiowano" => "Saved and copied",
        "{} × {}  ·  grubość {} px" => "{} × {}  ·  size {} px",
        // ── Zasobnik
        "Otwórz SnapCiach" => "Open SnapCiach",
        "Otwórz folder z wycinkami" => "Open snips folder",
        "Zamknij SnapCiach" => "Quit SnapCiach",
        // ── Komunikaty
        "Nie udało się zapisać wycinka:\n{}" => "Couldn't save the snip:\n{}",
        "Nie udało się zapisać:\n{}" => "Couldn't save:\n{}",
        "{}\n\nObraz jest w schowku — możesz go wkleić ręcznie (Ctrl+V)." => "{}\n\nThe image is in the clipboard — you can paste it manually (Ctrl+V).",
        "{} nie jest uruchomiony" => "{} is not running",
        "Nie znalazłem okna {} — wklej ręcznie Ctrl+V" => "Couldn't find the {} window — paste manually with Ctrl+V",
        "Nie udało się przełączyć na {}" => "Couldn't switch to {}",
        "Wysyłanie do {} działa tylko w Windows" => "Sending to {} only works on Windows",
        "nie da się otworzyć obrazka: {}" => "can't open the image: {}",
        _ => return None,
    })
}

/// Liczba wycinków z poprawną odmianą.
pub fn snips_count(n: usize) -> String {
    if is_en() {
        return if n == 1 { "1 snip".into() } else { format!("{n} snips") };
    }
    let word = if n == 1 {
        "wycinek"
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        "wycinki"
    } else {
        "wycinków"
    };
    format!("{n} {word}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tlumaczenia() {
        set_lang("en");
        assert_eq!(t("Wycinki"), "Snips");
        assert_eq!(tf("Wersja {}", &[&"0.8.0"]), "Version 0.8.0");
        assert_eq!(tf("{} × {}  ·  grubość {} px", &[&10, &20, &4]), "10 × 20  ·  size 4 px");
        assert_eq!(snips_count(3), "3 snips");
        set_lang("pl");
        assert_eq!(t("Wycinki"), "Wycinki");
        assert_eq!(snips_count(3), "3 wycinki");
        assert_eq!(snips_count(5), "5 wycinków");
        assert_eq!(snips_count(22), "22 wycinki");
    }
}

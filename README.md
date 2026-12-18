# SnapCiach ✂️

Szybkie wycinanie ekranu dla Windows, napisane w Ruście. Zastępuje wolne Narzędzie Wycinanie.
Działa w tle (ikona obok zegara), ma instalator i **sam się aktualizuje** z GitHuba.

## Jak używać

**Okno SnapCiach** (menu Start albo klik w ikonę przy zegarze):

- u góry: **Wytnij** i tryby **Prostokąt / Okno / Cały ekran / Odręczny**
- po lewej: **Ostatnie wycinki**. Najedź, a miniaturka się podświetli; przytrzymaj chwilę, a się powiększy
  i pokaże Kopiuj / Zapisz / Otwórz / Usuń. Klik = kopiuj, podwójny klik = otwórz
- po prawej: **wszystkie ustawienia razem** (zapisują się same): skróty (kliknij i wciśnij klawisze),
  aplikacje „Wyślij do” z prawdziwymi ikonkami, zapis i schowek, kolory, dźwięki, autostart, aktualizacje
- zamknięcie okna (X) zostawia SnapCiach przy zegarze, więc skróty dalej działają

**Skrót** (domyślnie **PrtSc** albo **Alt+Shift+S**) od razu otwiera nakładkę. U góry jest pasek trybów,
jak w Wycinaniu.

| Co | Jak |
|---|---|
| Zaznacz obszar | przeciągnij myszką, a **wycinek od razu jest w schowku** |
| Okno / Cały ekran | wybierz tryb u góry i kliknij okno / monitor |
| Odręczny | obrysuj kształt (poza nim tło jest przezroczyste) |
| Kopiuj | **Ctrl+C** albo „Kopiuj” w panelu |
| Zapisz do folderu | **Enter**, **Ctrl+S**, ✓ albo „Zapisz” |
| Zapisz jako… | **Ctrl+Shift+S** albo „Zapisz jako…” |
| Wyślij do aplikacji | panel → Claude / ChatGPT / Discord / Messenger / WhatsApp |
| Zamknij | **Esc** albo prawy przycisk (wycinek zostaje w schowku i w historii) |
| Zaznacz od nowa | kliknij poza zaznaczeniem |

### Wyślij do…

SnapCiach przełącza na wybraną aplikację i **wkleja** wycinek. **Enter naciskasz Ty** — nic nie
wysyła się samo. Jeśli aplikacja nie jest otwarta, SnapCiach ją otwiera (albo stronę w przeglądarce)
i wkleja, gdy się pojawi. Działa też z kartą w przeglądarce (Chrome, Edge, Firefox, Opera, Brave…).

**Własne aplikacje:** Ustawienia → „Wyślij do” → „+ Dodaj aplikację” (nazwa, plik .exe,
fragment tytułu karty w przeglądarce, co otworzyć, gdy aplikacja jest zamknięta).

### Rysowanie na wycinku

P pisak · M zakreślacz · L linia · A strzałka · R prostokąt · E elipsa · 1–7 kolor ·
kółko myszy = grubość · Shift = proste kąty / kwadrat / koło · Ctrl+Z cofnij.
Każdy rysunek od razu trafia też do schowka.

## Pobieranie

**Stały link (zawsze najnowsza wersja):**
https://github.com/Ignacy3000/SnapCiach/releases/latest/download/SnapCiach-Instalator.exe

Ten instalator przy instalacji sam pobiera najnowszy SnapCiach, więc można go trzymać i dawać znajomym.
Zainstalowany SnapCiach sprawdza aktualizacje sam, a na dole okna jest **Sprawdź aktualizacje** / **Zainstaluj**.

## Instalacja i aktualizacje (GitHub)

Jednorazowo:

1. Załóż konto na github.com i utwórz **publiczne** repozytorium `SnapCiach`.
2. „uploading an existing file” → przeciągnij **całą zawartość** tego folderu (razem z folderem `.github`) → Commit.
3. Wydanie tworzy się samo po wysłaniu zmian w `Cargo.toml` (numer `version`).
4. Po ok. 5–8 minutach (zakładka **Actions**) w wydaniu pojawią się `SnapCiach-Setup.exe` i `snapciach.exe`.
5. Pobierz `SnapCiach-Setup.exe` i zainstaluj. Windows może pokazać „System Windows ochronił ten komputer”
   (program nie ma płatnego podpisu) → **Więcej informacji → Uruchom mimo to**.

Nowa wersja = podbijasz `version` w `Cargo.toml` (np. 0.2.1) i wysyłasz zmiany.
Zainstalowany SnapCiach sam to wykryje (10 s po starcie, potem co 6 h), pobierze w tle
i przełączy się na nową wersję, gdy nie robisz akurat wycinka.

## Budowanie u siebie (opcjonalnie)

Rust z https://rustup.rs, potem `build.bat` albo `cargo build --release`.
Wersja zbudowana lokalnie nie aktualizuje się sama (nie zna adresu repozytorium).

## Gdzie co jest

- ustawienia: `%APPDATA%\SnapCiach\config.json` (najwygodniej zmieniać w oknie → Ustawienia)
- historia (ostatnie 40 wycinków): `%LOCALAPPDATA%\SnapCiach\historia`
- autostart: wpis „SnapCiach” w `HKCU\…\CurrentVersion\Run` (uruchamia tylko program w tle)

## Struktura kodu

- `src/main.rs` — wybór roli: okno (`snapciach.exe`) albo program w tle (`--agent`)
- `src/ui.rs` — okno aplikacji (egui): Wytnij, tryby, historia, ustawienia
- `src/agent.rs` — program w tle: skróty, nakładka, tryby, edycja, animacje, zasobnik
- `src/modebar.rs` — tryby wycinania i pasek u góry nakładki
- `src/ipc.rs` — rozmowa okna z programem w tle (tylko lokalnie, z kluczem)
- `src/winutil.rs` — okna pod kursorem, autostart w rejestrze
- `src/panel.rs` — panel Kopiuj / Zapisz / Zapisz jako / Wyślij do
- `src/toolbar.rs` — pasek narzędzi do rysowania
- `src/shapes.rs` — pisak, zakreślacz, linia, strzałka, prostokąt, elipsa
- `src/jobs.rs` — schowek, zapis i wysyłanie w tle
- `src/sendto.rs` — szukanie okna aplikacji i wklejanie
- `src/update.rs` — ciche aktualizacje z GitHub Releases, jedna kopia programu
- `src/config.rs` — ustawienia i lista aplikacji
- `src/platform.rs` — zrzut ekranu, ikona w zasobniku
- `src/gfx.rs`, `src/theme.rs` — rysowanie, tekst, kolory, animacje
- `installer/snapciach.iss` — instalator (Inno Setup)
- `.github/workflows/release.yml` — automatyczne budowanie instalatora na GitHubie

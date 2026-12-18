# SnapCiach ✂️

Szybkie wycinanie ekranu dla Windows, napisane w Ruście. Zastępuje wolne Narzędzie Wycinanie.
Działa w tle (ikona obok zegara), ma instalator i **sam się aktualizuje** z GitHuba.

## Jak używać

| Co | Jak |
|---|---|
| Zrób wycinek | **PrtSc** albo **Alt+Shift+S** (albo ikona w zasobniku → „Zrób wycinek”) |
| Zaznacz obszar | przeciągnij myszką — **wycinek od razu jest w schowku** |
| Cały monitor | zwykły klik bez przeciągania |
| Kopiuj | **Ctrl+C** albo „Kopiuj” w panelu |
| Zapisz do folderu | **Enter**, **Ctrl+S**, ✓ albo „Zapisz” |
| Zapisz jako… | **Ctrl+Shift+S** albo „Zapisz jako…” |
| Wyślij do aplikacji | panel → Claude / ChatGPT / Discord / Messenger / WhatsApp |
| Zamknij | **Esc** albo prawy przycisk (wycinek zostaje w schowku) |
| Zaznacz od nowa | kliknij poza zaznaczeniem |

### Wyślij do…

SnapCiach przełącza na wybraną aplikację i **wkleja** wycinek. **Enter naciskasz Ty** — nic nie
wysyła się samo. Jeśli aplikacja nie jest otwarta, SnapCiach ją otwiera (albo stronę w przeglądarce)
i wkleja, gdy się pojawi. Działa też z kartą w przeglądarce (Chrome, Edge, Firefox, Opera, Brave…).

**Własne aplikacje:** ikona w zasobniku → „Ustawienia i aplikacje” otwiera `config.json`.
Dopisz np. Telegram:

```json
{ "name": "Telegram", "exe": ["telegram.exe"], "title": ["Telegram"], "open": "tg://", "color": [42, 171, 238] }
```

Po zapisaniu uruchom SnapCiach ponownie.

### Rysowanie na wycinku

P pisak · M zakreślacz · L linia · A strzałka · R prostokąt · E elipsa · 1–7 kolor ·
kółko myszy = grubość · Shift = proste kąty / kwadrat / koło · Ctrl+Z cofnij.
Każdy rysunek od razu trafia też do schowka.

## Instalacja i aktualizacje (GitHub)

Jednorazowo:

1. Załóż konto na github.com i utwórz **publiczne** repozytorium `SnapCiach`.
2. „uploading an existing file” → przeciągnij **całą zawartość** tego folderu (razem z folderem `.github`) → Commit.
3. Wyślij tag `v0.2.0` (albo **Releases → Draft a new release** → nowy tag `v0.2.0` → **Publish release**).
4. Po ok. 5–8 minutach (zakładka **Actions**) w wydaniu pojawią się `SnapCiach-Setup.exe` i `snapciach.exe`.
5. Pobierz `SnapCiach-Setup.exe` i zainstaluj. Windows może pokazać „System Windows ochronił ten komputer”
   (program nie ma płatnego podpisu) → **Więcej informacji → Uruchom mimo to**.

Nowa wersja = wrzucasz zmienione pliki i publikujesz wydanie z wyższym numerem (np. `v0.2.1`).
Zainstalowany SnapCiach sam to wykryje (10 s po starcie, potem co 6 h), pobierze w tle
i przełączy się na nową wersję, gdy nie robisz akurat wycinka.

## Budowanie u siebie (opcjonalnie)

Rust z https://rustup.rs, potem `build.bat` albo `cargo build --release`.
Wersja zbudowana lokalnie nie aktualizuje się sama (nie zna adresu repozytorium).

## Ustawienia (`%APPDATA%\SnapCiach\config.json`)

- `auto_copy` — kopiuj od razu po zaznaczeniu (domyślnie `true`)
- `auto_update` — ciche aktualizacje (domyślnie `true`)
- `save_dir` — folder na wycinki (puste = Obrazy\SnapCiach)
- `apps` — lista aplikacji w panelu „Wyślij do”

Kolory motywu i czasy animacji: `src/theme.rs`.

## Struktura kodu

- `src/main.rs` — tryby (zaznaczanie → edycja → animacja), mysz, klawisze, start programu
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

// SnapCiach — szybkie wycinanie ekranu dla Windows, napisane w Ruście.
//
// Jeden plik .exe, dwie role:
//   snapciach.exe           → okno aplikacji (Wytnij, tryby, historia, ustawienia);
//                             przy okazji uruchamia program w tle, jeśli nie działa,
//   snapciach.exe --agent   → program w tle: skróty, nakładka do wycinania, ikona przy zegarze
//                             (uruchamiany razem z Windows),
//   snapciach.exe --snip    → od razu wycinanie (np. do własnego skrótu na pulpicie).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod config;
mod fonts;
mod gfx;
mod i18n;
mod icons;
mod ipc;
mod jobs;
mod modebar;
mod panel;
mod platform;
mod sendto;
mod shapes;
mod sounds;
mod theme;
mod toolbar;
mod ui;
mod update;
mod winutil;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);

    if has("--agent") || has("--updated") {
        agent::run(has("--updated"));
    } else if has("--snip") {
        if ipc::ensure_agent() {
            let _ = ipc::send("snip", std::time::Duration::from_secs(3600));
        }
    } else {
        ui::run(has("--restart"));
    }
}

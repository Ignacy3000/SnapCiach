//! Kolejka zadań w tle: schowek, zapis, „Zapisz jako”, wysyłanie do aplikacji.
//! Wszystko leci po kolei w jednym wątku, więc np. wklejenie do Discorda zawsze
//! dostaje już skopiowany obraz, a nakładka znika natychmiast.

use crate::i18n::{t, tf};
use crate::config::AppTarget;
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

pub enum Save {
    No,
    /// Do folderu wycinków, nazwa z datą.
    Auto(PathBuf),
    /// Okno „Zapisz jako” (startuje w podanym folderze).
    Ask(PathBuf),
}

pub struct Job {
    pub img: Arc<RgbaImage>,
    pub copy: bool,
    pub save: Save,
    pub send: Option<AppTarget>,
    /// Zapisz do historii (pokazywanej w oknie SnapCiach).
    pub history: bool,
}

impl Job {
    pub fn copy(img: Arc<RgbaImage>) -> Self {
        Self { img, copy: true, save: Save::No, send: None, history: false }
    }

    fn copy_only(&self) -> bool {
        self.copy && matches!(self.save, Save::No) && self.send.is_none() && !self.history
    }
}

pub struct Jobs {
    tx: Sender<Job>,
}

impl Jobs {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || worker(rx));
        Self { tx }
    }

    pub fn push(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}

fn worker(rx: Receiver<Job>) {
    let mut clipboard: Option<arboard::Clipboard> = None;
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        while let Ok(j) = rx.try_recv() {
            batch.push(j);
        }
        let n = batch.len();
        for (i, job) in batch.into_iter().enumerate() {
            // Seria szybkich kopiowań (po każdym rysunku) — wystarczy ostatnie.
            if job.copy_only() && i + 1 < n {
                continue;
            }
            run(job, &mut clipboard);
        }
    }
}

fn run(job: Job, clipboard: &mut Option<arboard::Clipboard>) {
    if job.copy {
        copy_to_clipboard(&job.img, clipboard);
    }
    if job.history {
        save_history(&job.img);
    }
    match &job.save {
        Save::No => {}
        Save::Auto(dir) => {
            if let Err(e) = std::fs::create_dir_all(dir).map_err(|e| e.to_string()).and_then(|_| save_png(&job.img, &dir.join(file_name()))) {
                warn(&tf("Nie udało się zapisać wycinka:\n{}", &[&e]));
            }
        }
        Save::Ask(dir) => {
            let _ = std::fs::create_dir_all(dir);
            let picked = rfd::FileDialog::new()
                .set_title(t("Zapisz wycinek — SnapCiach"))
                .set_directory(dir)
                .set_file_name(file_name())
                .add_filter(t("Obraz PNG"), &["png"])
                .save_file();
            if let Some(mut path) = picked {
                if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("png")) {
                    path.set_extension("png");
                }
                if let Err(e) = save_png(&job.img, &path) {
                    warn(&tf("Nie udało się zapisać:\n{}", &[&e]));
                }
            }
        }
    }
    if let Some(target) = &job.send {
        if let Err(e) = crate::sendto::send_to(target) {
            warn(&tf("{}\n\nObraz jest w schowku — możesz go wkleić ręcznie (Ctrl+V).", &[&e]));
        }
    }
}

/// Zapisuje do historii i usuwa najstarsze ponad limit.
fn save_history(img: &RgbaImage) {
    let dir = crate::config::history_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _ = save_png(img, &dir.join(file_name()));
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
            .collect();
        files.sort();
        let extra = files.len().saturating_sub(crate::config::HISTORY_LIMIT);
        for f in files.into_iter().take(extra) {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn warn(msg: &str) {
    eprintln!("{msg}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("SnapCiach")
        .set_description(msg)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

fn file_name() -> String {
    format!("SnapCiach_{}.png", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S_%3f"))
}

fn copy_to_clipboard(img: &RgbaImage, clipboard: &mut Option<arboard::Clipboard>) {
    let data = || arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    };
    // Schowek bywa chwilowo zajęty przez inny program — próbujemy kilka razy.
    for _ in 0..5 {
        if clipboard.is_none() {
            *clipboard = arboard::Clipboard::new().ok();
        }
        if let Some(cb) = clipboard.as_mut() {
            if cb.set_image(data()).is_ok() {
                return;
            }
        }
        *clipboard = None;
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    eprintln!("Nie udało się skopiować do schowka");
}

pub fn save_png(img: &RgbaImage, path: &Path) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    PngEncoder::new_with_quality(std::io::BufWriter::new(f), CompressionType::Fast, FilterType::Adaptive)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())
}

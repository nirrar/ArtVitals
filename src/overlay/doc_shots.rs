//! Narzedzie deweloperskie (tylko build debug): automatyczne zrzuty ekranu do README.
//!
//! Wlaczane zmienna `ARTVITALS_DOC_SHOTS=<katalog>` (najlepiej razem z `ARTVITALS_DEMO=1`
//! i osobnym `ARTVITALS_CONFIG_DIR`). Po rozgrzewce program sam:
//! 0. dopasowuje szerokosc paskow kompaktowych do tresci,
//! 1. zrzuca overlay przez `request_screenshot` - surowe RGBA z kanalem alfa (`overlay.rgba`),
//!    wiec karty mozna potem nalozyc na dowolne tlo,
//! 2. wyciaga okno konfiguracji na wierzch i kopiuje je z ekranu (`settings.rgba`),
//! 3. otwiera okno edycji pierwszego paska kompaktowego, przewija do jego sekcji (`strip-settings.rgba`),
//! 4. konczy dzialanie.
//!
//! Format `.rgba`: naglowek `szerokosc` i `wysokosc` (u32 little endian), potem piksele RGBA
//! (overlay - z alfa premultiplikowana, jak w buforze OpenGL). Skladanie w PNG robi skrypt poza programem.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, ViewportCommand};

use super::app::OverlayApp;
use super::settings::{settings_title, viewport_id};
use crate::config::WidgetKind;

pub struct DocShots {
    dir: PathBuf,
    start: Instant,
    step: u8,
    /// Overlay ukryty na czas zrzutow okna konfiguracji (inaczej zaslania je na ekranie).
    pub hide_overlay: bool,
}

impl DocShots {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("ARTVITALS_DOC_SHOTS")?);
        log::info!("Zrzuty do README: {}", dir.display());
        Some(Self { dir, start: Instant::now(), step: 0, hide_overlay: false })
    }
}

fn save_raw(image: &ColorImage, path: &Path) {
    let [w, h] = image.size;
    let mut bytes = Vec::with_capacity(8 + w * h * 4);
    bytes.extend_from_slice(&(w as u32).to_le_bytes());
    bytes.extend_from_slice(&(h as u32).to_le_bytes());
    for pixel in &image.pixels {
        bytes.extend_from_slice(&pixel.to_array());
    }
    match std::fs::write(path, bytes) {
        Ok(()) => log::info!("Zapisano zrzut {}", path.display()),
        Err(err) => log::error!("Zapis zrzutu {} nieudany: {err}", path.display()),
    }
}

fn capture_settings(dir: &Path, name: &str) {
    match super::win32::capture_window(settings_title()) {
        Some(image) => save_raw(&image, &dir.join(format!("{name}.rgba"))),
        None => log::error!("Nie udalo sie zrzucic okna konfiguracji ({name})"),
    }
}

impl OverlayApp {
    /// Kolejny krok zrzutow; wywolywane w kazdej klatce glownego viewportu.
    pub(super) fn run_doc_shots(&mut self, ctx: &egui::Context) {
        let Some(shots) = &mut self.doc_shots else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(100));
        let t = shots.start.elapsed().as_secs_f32();
        let dir = shots.dir.clone();
        match shots.step {
            0 if t > 1.5 => {
                shots.step = 1;
                // Paski z pliku maja reczna szerokosc - dopasowanie jak po przycisku "Dopasuj".
                let strips: Vec<u64> =
                    self.config.widgets.iter().filter(|w| w.kind == WidgetKind::Strip).map(|w| w.id).collect();
                for id in strips {
                    self.fit_strip(ctx, id);
                }
            }
            1 if t > 5.0 => {
                let path = dir.join("overlay.rgba");
                ctx.request_screenshot(move |image| save_raw(&image, &path));
                shots.step = 2;
            }
            2 if t > 6.0 => {
                // Okno musi byc na wierzchu - zrzut GDI kopiuje piksele z ekranu.
                ctx.send_viewport_cmd_to(viewport_id(), ViewportCommand::Focus);
                shots.hide_overlay = true;
                shots.step = 3;
            }
            3 if t > 8.0 => {
                capture_settings(&dir, "settings");
                shots.step = 4;
                if let Some(id) = self.config.widgets.iter().find(|w| w.kind == WidgetKind::Strip).map(|w| w.id) {
                    self.settings.open_widget_sheet(id);
                    self.settings.scroll_to_strip_section = true;
                }
            }
            4 if t > 11.0 => {
                capture_settings(&dir, "strip-settings");
                shots.step = 5;
            }
            5 => {
                self.doc_shots = None;
                self.quit(ctx);
            }
            _ => {}
        }
    }
}

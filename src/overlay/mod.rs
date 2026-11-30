//! Warstwa okien: overlay nad gra (`app`), okno konfiguracji (`settings`, kontrolki w `ui_kit`,
//! rozmyte tlo pod wyskakujacymi oknami w `blur`), ikona w zasobniku (`tray`),
//! logika przyciagania kart (`layout`), globalny skrot (`hotkey`) i obserwator pliku (`watcher`).
//! W buildzie debug dodatkowo `doc_shots` - automatyczne zrzuty ekranu do README.

mod app;
mod blur;
#[cfg(debug_assertions)]
mod doc_shots;
mod hotkey;
mod layout;
mod screenshot;
mod settings;
mod tray;
mod ui_kit;
mod watcher;
mod win32;

pub use app::OverlayApp;

//! Warstwa okien: overlay nad gra (`app`), okno konfiguracji (`settings`, panel boczny `panel`, kontrolki w `ui_kit`,
//! rozmyte tlo pod wyskakujacymi oknami w `blur`), ikona w zasobniku (`tray`),
//! podglad ekranu z przeciaganiem kart (`canvas`), grupy przy krawedziach (`groups`), cofanie (`history`), przewodnik (`guide`),
//! logika przyciagania kart (`layout`), globalny skrot (`hotkey`) i obserwator pliku (`watcher`).
//! W buildzie debug dodatkowo `doc_shots` - automatyczne zrzuty ekranu do README.

mod app;
mod blur;
mod canvas;
#[cfg(debug_assertions)]
mod doc_shots;
mod groups;
mod guide;
mod history;
mod hotkey;
mod layout;
mod panel;
mod screenshot;
mod settings;
mod tray;
mod ui_kit;
mod watcher;
mod win32;

pub use app::OverlayApp;

//! Globalne skroty klawiszowe: pokaz/ukryj overlay w grze, otworz/zamknij okno konfiguracji,
//! start/stop nagrywania sesji, nastepny uklad kart.
//!
//! `GlobalHotKeyManager` musi powstac w watku z petla komunikatow Win32 - czyli
//! w glownym watku eframe (tworzymy go w `OverlayApp::new`).
//! Zdarzenie budzi UI przez `request_repaint`, bo okno click-through bez fokusu
//! nie dostaje innych zdarzen i inaczej skrot zadzialalby dopiero przy kolejnym odswiezeniu.
//! Wymagany jest modyfikator (Ctrl/Alt/Shift), zeby nie zablokowac zwyklego klawisza w grze.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Key, Modifiers};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::config::Config;
use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeySlot {
    /// Pokaz/ukryj overlay w grze.
    Overlay,
    /// Otworz/zamknij okno konfiguracji.
    Settings,
    /// Zacznij/zakoncz nagrywanie sesji.
    Recording,
    /// Przelacz na nastepny uklad kart (domyslnie nieustawiony).
    Layout,
}

impl HotkeySlot {
    pub const ALL: [HotkeySlot; 4] =
        [HotkeySlot::Overlay, HotkeySlot::Settings, HotkeySlot::Recording, HotkeySlot::Layout];

    pub fn index(self) -> usize {
        match self {
            HotkeySlot::Overlay => 0,
            HotkeySlot::Settings => 1,
            HotkeySlot::Recording => 2,
            HotkeySlot::Layout => 3,
        }
    }

    /// Skrot zapisany w konfiguracji; pusty = wylaczony.
    pub fn text(self, config: &Config) -> &str {
        match self {
            HotkeySlot::Overlay => &config.overlay_hotkey,
            HotkeySlot::Settings => &config.settings_hotkey,
            HotkeySlot::Recording => &config.record_hotkey,
            HotkeySlot::Layout => &config.layout_hotkey,
        }
    }

    pub fn text_mut(self, config: &mut Config) -> &mut String {
        match self {
            HotkeySlot::Overlay => &mut config.overlay_hotkey,
            HotkeySlot::Settings => &mut config.settings_hotkey,
            HotkeySlot::Recording => &mut config.record_hotkey,
            HotkeySlot::Layout => &mut config.layout_hotkey,
        }
    }
}

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    current: [Option<HotKey>; HotkeySlot::ALL.len()],
    /// Identyfikatory wcisnietych skrotow od ostatniego sprawdzenia.
    pressed: Arc<Mutex<Vec<u32>>>,
}

impl Hotkeys {
    pub fn new(ctx: &egui::Context) -> Self {
        let manager = GlobalHotKeyManager::new()
            .map_err(|err| log::error!("Globalne skroty niedostepne: {err}"))
            .ok();
        let pressed = Arc::new(Mutex::new(Vec::new()));
        let queue = pressed.clone();
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() == HotKeyState::Pressed {
                if let Ok(mut queue) = queue.lock() {
                    queue.push(event.id());
                }
                ctx.request_repaint();
            }
        }));
        Self { manager, current: [None; HotkeySlot::ALL.len()], pressed }
    }

    /// Rejestruje nowy skrot w danym miejscu. Przy bledzie (np. skrot zajety przez inny
    /// program albo uzyty juz w drugim miejscu) przywraca poprzedni i zwraca opis problemu.
    /// Pusty tekst wylacza skrot.
    pub fn set(&mut self, slot: HotkeySlot, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            if let Some((manager, previous)) = self.manager.as_ref().zip(self.current[slot.index()].take()) {
                let _ = manager.unregister(previous);
            }
            return Ok(());
        }
        let hotkey: HotKey = text.parse().map_err(|err| format!("{} \"{text}\": {err}", tr("Niepoprawny skrót", "Invalid shortcut")))?;
        let Some(manager) = &self.manager else {
            return Err(tr("Menedżer skrótów nie działa", "Shortcut manager is not working").to_owned());
        };
        let i = slot.index();
        if self.current[i] == Some(hotkey) {
            return Ok(());
        }
        if self.current.contains(&Some(hotkey)) {
            return Err(format!(
                "{} \"{text}\" {}",
                tr("Skrót", "Shortcut"),
                tr("jest już używany do innej akcji", "is already used for another action")
            ));
        }
        let previous = self.current[i].take();
        if let Some(previous) = previous {
            let _ = manager.unregister(previous);
        }
        match manager.register(hotkey) {
            Ok(()) => {
                log::info!("Skrot {slot:?}: {text}");
                self.current[i] = Some(hotkey);
                Ok(())
            }
            Err(err) => {
                if let Some(previous) = previous
                    && manager.register(previous).is_ok()
                {
                    self.current[i] = Some(previous);
                }
                log::warn!("Rejestracja skrotu {text} nieudana: {err}");
                Err(format!(
                    "{} \"{text}\" - {}",
                    tr("Nie można ustawić", "Can't set"),
                    tr("skrót zajęty przez inny program", "shortcut is taken by another program")
                ))
            }
        }
    }

    /// Przechodzi ze skrotow `old` na `new`. Zmieniane sa najpierw zwalniane, bo dwie akcje mogly zamienic
    /// sie skrotami. Zajetego skrotu nie da sie ustawic - wtedy zostaje poprzedni, jesli jest wolny.
    pub fn replace(&mut self, old: &Config, new: &Config) -> Result<(), String> {
        let changed: Vec<HotkeySlot> = HotkeySlot::ALL.into_iter().filter(|slot| slot.text(old) != slot.text(new)).collect();
        for slot in &changed {
            self.set(*slot, "")?;
        }
        let failed: Vec<(HotkeySlot, String)> =
            changed.into_iter().filter_map(|slot| self.set(slot, slot.text(new)).err().map(|err| (slot, err))).collect();
        for (slot, _) in &failed {
            let _ = self.set(*slot, slot.text(old));
        }
        failed.into_iter().next().map_or(Ok(()), |(_, err)| Err(err))
    }

    /// Zwraca skroty wcisniete od ostatniego wywolania.
    pub fn take_pressed(&self) -> Vec<HotkeySlot> {
        let ids: Vec<u32> = self.pressed.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        ids.into_iter()
            .filter_map(|id| {
                HotkeySlot::ALL
                    .into_iter()
                    .find(|slot| self.current[slot.index()].is_some_and(|h| h.id() == id))
            })
            .collect()
    }
}

/// Buduje tekst skrotu w formacie rozumianym przez global-hotkey, np. `ctrl+shift+O`.
/// Wymaga co najmniej jednego modyfikatora, zeby nie zablokowac zwyklego klawisza w grze.
pub fn hotkey_string(modifiers: Modifiers, key: Key) -> Option<String> {
    if !(modifiers.ctrl || modifiers.alt || modifiers.shift) {
        return None;
    }
    let mut parts = Vec::new();
    if modifiers.ctrl {
        parts.push("ctrl");
    }
    if modifiers.alt {
        parts.push("alt");
    }
    if modifiers.shift {
        parts.push("shift");
    }
    let text = format!("{}+{}", parts.join("+"), key.name());
    // Weryfikujemy od razu parserem biblioteki - nie kazda nazwa klawisza egui jest wspierana.
    text.parse::<HotKey>().ok().map(|_| text)
}

/// Rozbija zapisany skrot na modyfikatory i klawisz (do edytora "z klockow").
pub fn split_hotkey(text: &str) -> (Modifiers, Option<Key>) {
    let mut modifiers = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "alt" | "option" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            _ => key = Key::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(part)),
        }
    }
    (modifiers, key)
}

/// Klawisze, ktore mozna wybrac w edytorze "z klockow" (tylko obslugiwane przez global-hotkey).
pub fn selectable_keys() -> Vec<Key> {
    let probe = Modifiers { ctrl: true, ..Default::default() };
    Key::ALL
        .iter()
        .copied()
        .filter(|key| !matches!(key, Key::Escape | Key::Enter | Key::Tab | Key::Backspace))
        .filter(|key| hotkey_string(probe, *key).is_some())
        .collect()
}

/// Czytelne czesci skrotu do wyswietlenia jako "klocki", np. ["Ctrl", "Shift", "O"].
pub fn hotkey_parts(text: &str) -> Vec<String> {
    let (modifiers, key) = split_hotkey(text);
    let mut parts = Vec::new();
    if modifiers.ctrl {
        parts.push("Ctrl".to_owned());
    }
    if modifiers.alt {
        parts.push("Alt".to_owned());
    }
    if modifiers.shift {
        parts.push("Shift".to_owned());
    }
    if let Some(key) = key {
        parts.push(key.symbol_or_name().to_owned());
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_parseable_hotkey_strings() {
        let mods = Modifiers { ctrl: true, shift: true, ..Default::default() };
        assert_eq!(hotkey_string(mods, Key::O).as_deref(), Some("ctrl+shift+O"));
        assert_eq!(hotkey_string(mods, Key::F5).as_deref(), Some("ctrl+shift+F5"));
        assert_eq!(hotkey_string(Modifiers::NONE, Key::O), None);
    }

    #[test]
    fn split_roundtrips_with_builder() {
        let (mods, key) = split_hotkey("ctrl+alt+F7");
        assert!(mods.ctrl && mods.alt && !mods.shift);
        assert_eq!(key, Some(Key::F7));
        assert_eq!(hotkey_string(mods, key.unwrap()).as_deref(), Some("ctrl+alt+F7"));
    }

    #[test]
    fn selectable_keys_contain_common_keys() {
        let keys = selectable_keys();
        assert!(keys.contains(&Key::O) && keys.contains(&Key::F12) && keys.contains(&Key::Home));
        assert!(!keys.contains(&Key::Escape));
    }

    /// Rejestruje na chwile prawdziwe skroty w systemie: `cargo test -- --ignored swapped_shortcuts`.
    #[test]
    #[ignore = "zajmuje globalne skroty w systemie"]
    fn swapped_shortcuts_are_both_registered() {
        let config = |overlay: &str, settings: &str| Config {
            overlay_hotkey: overlay.to_owned(),
            settings_hotkey: settings.to_owned(),
            record_hotkey: String::new(),
            ..Config::default()
        };
        let (none, a, b) = (config("", ""), "ctrl+alt+shift+F9", "ctrl+alt+shift+F10");
        let mut hotkeys = Hotkeys::new(&egui::Context::default());
        let ids = |hotkeys: &Hotkeys| [0, 1].map(|i| hotkeys.current[i].map(|h| h.id()));
        hotkeys.replace(&none, &config(a, b)).unwrap();
        let before = ids(&hotkeys);
        hotkeys.replace(&config(a, b), &config(b, a)).unwrap();
        assert_eq!(ids(&hotkeys), [before[1], before[0]]);
        // Bledny skrot zostawia poprzedni.
        assert!(hotkeys.replace(&config(b, a), &config("ctrl+??", a)).is_err());
        assert_eq!(ids(&hotkeys), [before[1], before[0]]);
        hotkeys.replace(&config(b, a), &none).unwrap();
        assert_eq!(ids(&hotkeys), [None, None]);
    }
}

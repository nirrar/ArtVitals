//! Cofanie i ponawianie zmian kart (Ctrl+Z / Ctrl+Y).
//!
//! Zmian nie zglaszaja poszczegolne kontrolki: `observe` porownuje uklad z ostatnio zapamietanym
//! i robi wpis, gdy uzytkownik skonczyl ruch (brak wcisnietej myszy i edycji tekstu). Dzieki temu
//! jedno przeciagniecie suwaka albo karty to jeden krok, a nowe opcje kart sa cofane automatycznie.
//! Historia obejmuje karty i grupy, bez ustawien ogolnych.

use crate::config::{CardLayout, Config};

const MAX_STEPS: usize = 100;

#[derive(Default)]
pub struct History {
    current: Option<CardLayout>,
    /// Powiekszenie tekstu, dla ktorego zapisano rozmiary kart.
    font_boost: u32,
    undo: Vec<CardLayout>,
    redo: Vec<CardLayout>,
}

impl History {
    /// Zapamietuje zakonczona zmiane.
    pub fn observe(&mut self, config: &Config) {
        // Rozmiary kart zaleza od powiekszenia tekstu - starych krokow nie da sie wtedy przywrocic.
        if self.current.is_none() || self.font_boost != config.font_boost {
            *self = Self { current: Some(CardLayout::of(config)), font_boost: config.font_boost, ..Self::default() };
            return;
        }
        let now = CardLayout::of(config);
        if self.current.as_ref() == Some(&now) {
            return;
        }
        self.undo.extend(self.current.replace(now));
        self.redo.clear();
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Cofa ostatnia zmiane; `false`, gdy nie ma czego cofnac.
    pub fn undo(&mut self, config: &mut Config) -> bool {
        self.observe(config);
        let Some(previous) = self.undo.pop() else { return false };
        previous.clone().restore(config);
        self.redo.extend(self.current.replace(previous));
        true
    }

    pub fn redo(&mut self, config: &mut Config) -> bool {
        self.observe(config);
        let Some(next) = self.redo.pop() else { return false };
        next.clone().restore(config);
        self.undo.extend(self.current.replace(next));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Anchor;

    #[test]
    fn undo_and_redo_restore_cards() {
        let mut config = Config::default();
        let original = CardLayout::of(&config);
        let mut history = History::default();
        history.observe(&config);
        config.widgets[0].title = "A".to_owned();
        history.observe(&config);
        config.widgets.remove(1);
        // Cofniecie obejmuje tez zmiane, ktorej jeszcze nie zapamietano.
        assert!(history.undo(&mut config));
        assert_eq!((config.widgets.len(), config.widgets[0].title.as_str()), (2, "A"));
        assert!(history.undo(&mut config));
        assert!(CardLayout::of(&config) == original);
        assert!(!history.undo(&mut config));
        assert!(history.redo(&mut config) && history.redo(&mut config));
        assert_eq!(config.widgets.len(), 1);
        assert!(!history.can_redo());
    }

    #[test]
    fn computed_positions_are_not_a_change() {
        let mut config = Config::default();
        config.widgets[0].anchor = Anchor::TopLeft;
        let mut history = History::default();
        history.observe(&config);
        config.widgets[0].pos = [500.0, 500.0];
        history.observe(&config);
        assert!(!history.can_undo());
        config.set_font_boost(2);
        history.observe(&config);
        assert!(!history.can_undo());
    }
}

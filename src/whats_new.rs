//! Lista zmian pokazywana raz po aktualizacji programu (okno "Co nowego").
//!
//! Krotki wyciag z CHANGELOG.md w obu jezykach - przy wydaniu z nowymi funkcjami dopisz wpis na poczatku `RELEASES`.

use crate::i18n::tr;
use crate::update::Version;

pub struct Release {
    pub version: &'static str,
    /// Zmiany: (po polsku, po angielsku).
    changes: &'static [(&'static str, &'static str)],
}

impl Release {
    pub fn changes(&self) -> impl Iterator<Item = &'static str> {
        self.changes.iter().map(|(pl, en)| tr(pl, en))
    }
}

/// Od najnowszej.
const RELEASES: [Release; 3] = [
    Release {
        version: "0.12.0",
        changes: &[
            ("Co ogranicza GPU: moc, temperatura czy napięcie. Jako karta, w układach do podkręcania i w raportach.", "What limits the GPU: power, temperature or voltage. As a card, in the tuning setups and in reports."),
            ("Porównanie dwóch nagrań przed zmianą i po niej: FPS, 1% low, temperatury, moc i różnice w procentach. Panel boczny, „Nagrywanie”.", "Compare two recordings, before and after a change: FPS, 1% low, temperatures, power and differences in percent. Side panel, \"Recording\"."),
            ("Własny skrót do przełączania układów w grze. Ustawisz go w Ogólnych, domyślnie jest wyłączony.", "Your own shortcut for switching layouts in game. Set it in General, it is off by default."),
            ("Sprawdzanie nowych wersji, do włączenia w Ogólnych.", "A check for new versions, which you can turn on in General."),
            ("To okno: lista zmian po każdej aktualizacji.", "This window: a list of changes after every update."),
        ],
    },
    Release {
        version: "0.11.1",
        changes: &[
            ("Gotowe układy na liście „Układ”. Możesz je zmieniać, a własny układ zostaje nietknięty.", "Ready setups in the \"Layout\" list. You can edit them, and your own layout stays untouched."),
        ],
    },
    Release {
        version: "0.11.0",
        changes: &[
            ("Osobne układy kart dla 32 gier e-sportowych, włączane po wykryciu gry.", "Separate card layouts for 32 esports games, turned on when the game is detected."),
            ("Karta „Status”, gotowe układy do podkręcania i undervoltingu oraz przewodnik po programie.", "The \"Status\" card, ready setups for overclocking and undervolting, and a program guide."),
        ],
    },
];

/// Wydania nowsze niz `seen`. Nieznana wersja (konfiguracja sprzed tego okna) = tylko najnowsze.
pub fn since(seen: &str) -> &'static [Release] {
    let count = match Version::parse(seen) {
        Some(seen) => RELEASES.iter().take_while(|r| Version::parse(r.version).is_some_and(|v| v > seen)).count(),
        None => 1,
    };
    &RELEASES[..count]
}

/// Wszystkie opisane wydania - gdy uzytkownik sam otwiera liste.
pub fn all() -> &'static [Release] {
    &RELEASES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_releases_newer_than_the_last_seen() {
        let versions = |seen| since(seen).iter().map(|r| r.version).collect::<Vec<_>>();
        assert_eq!(versions("0.11.0"), ["0.12.0", "0.11.1"]);
        assert_eq!(versions(""), ["0.12.0"]);
        assert!(versions("99.0.0").is_empty());
    }

    #[test]
    fn releases_are_ordered_and_not_from_the_future() {
        let versions: Vec<_> = RELEASES.iter().map(|r| Version::parse(r.version).unwrap()).collect();
        assert!(versions.is_sorted_by(|a, b| a > b));
        assert!(versions[0] <= Version::parse(crate::VERSION).unwrap());
    }
}

//! Szablony ukladow dla gier e-sportowych: pliki exe, wolne miejsce na ekranie i zestaw kart.
//!
//! Miejsce (`anchor`) dobrane tak, zeby karty nie zaslanialy minimapy, listy zabojstw, zdrowia,
//! amunicji ani umiejetnosci w domyslnym interfejsie gry. Interfejsy sie zmieniaja, a gracz moze
//! je przestawic - dlatego uklad gry jest edytowalny jak kazdy inny.
//! Zestaw jest celowo maly: karta "Status" (wszystko OK albo konkretny problem), FPS i sprzet.

use crate::config::{Anchor, ExtraChart, WidgetConfig, WidgetKind};
use crate::metrics::Metric;

pub struct GameTemplate {
    /// Staly klucz w config.toml.
    pub key: &'static str,
    pub name: &'static str,
    /// Nazwy procesow (bez rozrozniania wielkosci liter).
    pub exes: &'static [&'static str],
    anchor: Anchor,
    /// Progi FPS (ostrzezenie, krytyczny).
    fps: (f32, f32),
}

/// Strzelanki sieciowe: ponizej 120 FPS czuc opoznienie na monitorach 144 Hz i szybszych.
const FAST: (f32, f32) = (120.0, 60.0);
const STANDARD: (f32, f32) = (60.0, 30.0);
/// Gry ze stalym 60 FPS - drobne wahania pomiaru nie moga dawac ostrzezenia.
const LOCKED_60: (f32, f32) = (57.0, 50.0);

const fn game(
    key: &'static str,
    name: &'static str,
    exes: &'static [&'static str],
    anchor: Anchor,
    fps: (f32, f32),
) -> GameTemplate {
    GameTemplate { key, name, exes, anchor, fps }
}

pub const GAMES: &[GameTemplate] = &[
    // Radar i pieniadze lewy gorny rog, zabojstwa prawy gorny, zdrowie i amunicja na dole.
    game("cs2", "Counter-Strike 2", &["cs2.exe"], Anchor::Left, FAST),
    game("valorant", "VALORANT", &["VALORANT-Win64-Shipping.exe"], Anchor::Left, FAST),
    // Minimapa prawy dolny rog, wynik prawy gorny, czat lewy dolny, kliknieta postac lewy gorny.
    game("league_of_legends", "League of Legends / TFT", &["League of Legends.exe"], Anchor::Left, STANDARD),
    // Pasek bohaterow na gorze, minimapa lewy dolny rog, menu lewy gorny.
    game("dota2", "Dota 2", &["dota2.exe"], Anchor::TopRight, STANDARD),
    game("overwatch2", "Overwatch 2", &["Overwatch.exe"], Anchor::TopLeft, FAST),
    game("rainbow_six_siege", "Rainbow Six Siege", &["RainbowSix.exe", "RainbowSix_DX11.exe", "RainbowSix_Vulkan.exe"], Anchor::TopLeft, FAST),
    // Minimapa lewy gorny rog, druzyna i zabojstwa prawy gorny.
    game("apex_legends", "Apex Legends", &["r5apex.exe", "r5apex_dx12.exe"], Anchor::Left, FAST),
    // Minimapa prawy gorny rog, druzyna i zadania lewy gorny.
    game("fortnite", "Fortnite", &["FortniteClient-Win64-Shipping.exe"], Anchor::Left, FAST),
    game("pubg", "PUBG: Battlegrounds", &["TslGame.exe"], Anchor::TopLeft, FAST),
    // Minimapa lewy gorny rog, druzyna lewy dolny.
    game("call_of_duty", "Call of Duty / Warzone", &["cod.exe", "cod24-cod.exe", "cod25-cod.exe"], Anchor::Left, FAST),
    game("battlefield6", "Battlefield 6", &["bf6.exe"], Anchor::TopLeft, FAST),
    game("marvel_rivals", "Marvel Rivals", &["Marvel-Win64-Shipping.exe"], Anchor::TopLeft, FAST),
    game("the_finals", "THE FINALS", &["Discovery.exe", "Discovery-d.exe"], Anchor::Left, FAST),
    game("deadlock", "Deadlock", &["deadlock.exe", "project8.exe"], Anchor::TopRight, FAST),
    game("crossfire", "CrossFire", &["crossfire.exe"], Anchor::Left, FAST),
    // Czat lewy gorny rog, dopalacz prawy dolny.
    game("rocket_league", "Rocket League", &["RocketLeague.exe"], Anchor::BottomLeft, FAST),
    game("trackmania", "Trackmania", &["Trackmania.exe"], Anchor::TopLeft, FAST),
    // Wynik lewy gorny rog, radar i zawodnicy na dole.
    game("ea_fc", "EA SPORTS FC", &["FC25.exe", "FC26.exe", "FC27.exe"], Anchor::TopRight, LOCKED_60),
    // Paski zdrowia na gorze, wskazniki specjalne w dolnych rogach.
    game("street_fighter6", "Street Fighter 6", &["StreetFighter6.exe"], Anchor::Bottom, LOCKED_60),
    game("tekken8", "TEKKEN 8", &["Polaris-Win64-Shipping.exe"], Anchor::Bottom, LOCKED_60),
    // Minimapa lewy dolny rog, surowce prawy gorny.
    game("starcraft2", "StarCraft II", &["SC2_x64.exe", "SC2.exe"], Anchor::TopLeft, STANDARD),
    game("warcraft3", "Warcraft III", &["Warcraft III.exe"], Anchor::Left, STANDARD),
    game("age_of_empires2", "Age of Empires II: DE", &["AoE2DE_s.exe"], Anchor::Left, STANDARD),
    game("age_of_empires4", "Age of Empires IV", &["RelicCardinal.exe"], Anchor::Left, STANDARD),
    game("halo_infinite", "Halo Infinite", &["HaloInfinite.exe"], Anchor::Left, FAST),
    game("world_of_tanks", "World of Tanks", &["WorldOfTanks.exe"], Anchor::TopRight, STANDARD),
    game("world_of_warcraft", "World of Warcraft", &["Wow.exe"], Anchor::Left, STANDARD),
    game("brawlhalla", "Brawlhalla", &["Brawlhalla.exe"], Anchor::Bottom, LOCKED_60),
    game("mortal_kombat1", "Mortal Kombat 1", &["MK12.exe"], Anchor::Bottom, LOCKED_60),
    game("iracing", "iRacing", &["iRacingSim64DX11.exe"], Anchor::Left, STANDARD),
    game("assetto_corsa_comp", "Assetto Corsa Competizione", &["AC2-Win64-Shipping.exe"], Anchor::Left, STANDARD),
    game("osu", "osu!", &["osu!.exe"], Anchor::BottomLeft, FAST),
];

pub fn by_key(key: &str) -> Option<&'static GameTemplate> {
    GAMES.iter().find(|g| g.key == key)
}

pub fn by_exe(exe: &str) -> Option<&'static GameTemplate> {
    GAMES.iter().find(|g| g.exes.iter().any(|e| e.eq_ignore_ascii_case(exe)))
}

impl GameTemplate {
    pub fn cards(&self) -> Vec<WidgetConfig> {
        glance_cards(self.anchor, self.fps)
    }
}

/// Karty do oceny jednym rzutem oka. Paski trzeba jeszcze dopasowac do tresci.
pub fn glance_cards(anchor: Anchor, fps: (f32, f32)) -> Vec<WidgetConfig> {
    let strip = |id, metric, extra: &[Metric]| {
        let mut widget = WidgetConfig::new(id, metric, WidgetKind::Strip, [0.0, 0.0]);
        for metric in extra {
            widget.add_extra(*metric, ExtraChart::Value);
        }
        widget
    };
    let mut frames = strip(2, Metric::Fps, &[Metric::FpsLow1, Metric::FrameTime]);
    (frames.warn_threshold, frames.crit_threshold) = fps;
    let mut cards = vec![
        WidgetConfig::new(1, Metric::Status, WidgetKind::Status, [0.0, 0.0]),
        frames,
        strip(3, Metric::GpuLoad, &[Metric::GpuTemp]).without_load_warning(),
        strip(4, Metric::CpuLoad, &[Metric::CpuTemp]),
    ];
    if anchor.sides().0 == 0 {
        // Na srodku krawedzi karty stoja w rzedzie, a po bokach sa paski gry - zostaje to, co najwazniejsze.
        cards.truncate(2);
    }
    for card in &mut cards {
        card.anchor = anchor;
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_exes_are_unique() {
        let mut keys = std::collections::HashSet::new();
        let mut exes = std::collections::HashSet::new();
        for game in GAMES {
            assert!(keys.insert(game.key), "{}", game.key);
            assert!(game.exes.iter().all(|e| exes.insert(e.to_ascii_lowercase())), "{}", game.key);
            assert_ne!(game.anchor, Anchor::Free);
        }
        assert_eq!(by_exe("CS2.EXE").map(|g| g.key), Some("cs2"));
        assert!(by_exe("explorer.exe").is_none());
    }
}

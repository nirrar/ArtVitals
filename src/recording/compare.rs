//! Porownanie dwoch nagran ("przed" i "po") w jednym pliku HTML.
//!
//! Dane bierze z gotowych raportow (JSON w znaczniku `data`), wiec dziala takze dla nagran ze starszych
//! wersji. Szablon `compare.html` uzywa stylow z `report.html`, a definicje statystyk musza byc te same.

use std::path::{Path, PathBuf};

use super::report::TEMPLATE as REPORT_TEMPLATE;
use crate::i18n::{Lang, current, tr};

const TEMPLATE: &str = include_str!("compare.html");
const FOLDER_NAME: &str = "comparisons";
const DATA_START: &str = r#"<script type="application/json" id="data">"#;

/// Nagranie z raportem na dysku.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub report: PathBuf,
    pub game: String,
    /// Data z nazwy katalogu, `rrrr-mm-dd_gg-mm-ss` (z numerem, gdy byly dwa w tej samej sekundzie).
    stamp: String,
}

impl Entry {
    fn from_dir(dir: &Path) -> Option<Self> {
        let name = dir.file_name()?.to_str()?;
        let (game, stamp) = split_name(name)?;
        let report = dir.join(format!("{name}.html"));
        report.is_file().then(|| Self { report, game: game.to_owned(), stamp: stamp.to_owned() })
    }

    /// Np. `Gra · 2026-12-22 22:06:27`.
    pub fn label(&self) -> String {
        let (date, time) = self.stamp.split_at(10);
        format!("{} · {date} {}", self.game, time[1..].replacen('-', ":", 2))
    }
}

/// Dzieli `<gra>-<data>_<godzina>[-n]`; nazwa gry tez moze miec myslniki, wiec szukamy daty od konca.
fn split_name(name: &str) -> Option<(&str, &str)> {
    let is_stamp = |text: &str| {
        text.len() >= 19
            && text.bytes().zip(b"0000-00-00_00-00-00".iter()).all(|(c, p)| if *p == b'0' { c.is_ascii_digit() } else { c == *p })
    };
    name.rmatch_indices('-').map(|(i, _)| (&name[..i], &name[i + 1..])).find(|(_, stamp)| is_stamp(stamp))
}

/// Nagrania od najnowszego.
pub fn entries(folder: &Path) -> Vec<Entry> {
    let mut entries: Vec<Entry> = std::fs::read_dir(folder)
        .map(|dir| dir.filter_map(|e| Entry::from_dir(&e.ok()?.path())).collect())
        .unwrap_or_default();
    entries.sort_by(|a, b| b.stamp.cmp(&a.stamp));
    entries
}

/// Propozycja (przed, po): najnowsze nagranie i poprzednie z tej samej gry.
pub fn default_pair(entries: &[Entry]) -> Option<(usize, usize)> {
    let latest = entries.first()?;
    let previous = entries.iter().skip(1).position(|e| e.game == latest.game).map(|i| i + 1);
    previous.or((entries.len() > 1).then_some(1)).map(|before| (before, 0))
}

/// Tworzy porownanie w `folder\comparisons` i zwraca jego plik.
pub fn save(before: &Entry, after: &Entry, folder: &Path) -> Result<PathBuf, String> {
    let read = |entry: &Entry| std::fs::read_to_string(&entry.report).map_err(|err| format!("{}: {err}", entry.label()));
    let html = render(&read(before)?, &read(after)?)
        .ok_or_else(|| tr("raport nie zawiera danych nagrania", "the report has no recording data").to_owned())?;
    let dir = folder.join(FOLDER_NAME);
    let path = dir.join(format!("{}-{}_vs_{}.html", before.game, before.stamp, after.stamp));
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, html)).map_err(|err| err.to_string())?;
    Ok(path)
}

fn render(before: &str, after: &str) -> Option<String> {
    let style = between(REPORT_TEMPLATE, "<style>", "</style>")?;
    let lang = if current() == Lang::Pl { "pl" } else { "en" };
    // Kazdy znacznik wystepuje raz; dane na koncu, zeby ich tresc nie byla juz przeszukiwana.
    let (head, rest) = TEMPLATE.split_once("__ARTVITALS_BEFORE__")?;
    let (middle, tail) = rest.split_once("__ARTVITALS_AFTER__")?;
    let head = head.replacen("__ARTVITALS_LANG__", lang, 1).replacen("__ARTVITALS_STYLE__", style, 1);
    Some([&head, report_data(before)?, middle, report_data(after)?, tail].concat())
}

/// Dane z raportu. Generator zapisuje `<` jako `\u003c`, wiec znak wprost oznacza plik zmieniony recznie,
/// ktorego nie wolno wkleic do strony.
fn report_data(html: &str) -> Option<&str> {
    between(html, DATA_START, "</script>").filter(|json| json.starts_with('{') && !json.contains('<'))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}

#[cfg(test)]
mod tests {
    use super::super::{report, tests::session};
    use super::*;

    fn entry(game: &str, stamp: &str) -> Entry {
        Entry { report: PathBuf::new(), game: game.to_owned(), stamp: stamp.to_owned() }
    }

    #[test]
    fn recording_names_are_split_from_the_end() {
        assert_eq!(split_name("Half-Life-2026-12-22_22-06-27"), Some(("Half-Life", "2026-12-22_22-06-27")));
        assert_eq!(split_name("Żółw-2026-12-22_22-06-27-2"), Some(("Żółw", "2026-12-22_22-06-27-2")));
        assert_eq!(split_name("comparisons"), None);
        assert_eq!(entry("Gra", "2026-12-22_22-06-27").label(), "Gra · 2026-12-22 22:06:27");
    }

    #[test]
    fn newest_is_compared_with_the_previous_one_of_the_same_game() {
        let list = [entry("A", "3"), entry("B", "2"), entry("A", "1")];
        assert_eq!(default_pair(&list), Some((2, 0)));
        assert_eq!(default_pair(&list[1..]), Some((1, 0)));
        assert_eq!(default_pair(&list[..1]), None);
    }

    #[test]
    #[ignore = "wymaga katalogu z dwoma nagraniami w ARTVITALS_COMPARE"]
    fn compares_recordings_from_disk() {
        let folder = PathBuf::from(std::env::var("ARTVITALS_COMPARE").unwrap());
        let list = entries(&folder);
        let (before, after) = default_pair(&list).unwrap();
        println!("{}", save(&list[before], &list[after], &folder).unwrap().display());
    }

    #[test]
    fn comparison_embeds_both_recordings() {
        let html = report::render(&session());
        let page = render(&html, &html).unwrap();
        assert_eq!(page.matches(r#""game":"Game""#).count(), 2);
        assert!(!page.contains("__ARTVITALS_") && page.contains("--orange"));
        assert!(!page.contains("src=\"http") && !page.contains("@import"));
        let tampered = html.replace(r#""game":"Game""#, r#""game":"<img>""#);
        assert_eq!(render(&html, &tampered), None);
        assert_eq!(render("", &html), None);
    }

    #[test]
    fn odd_folders_and_damaged_reports_are_skipped() {
        let dir = std::env::temp_dir().join(format!("artvitals-compare-test-{}", std::process::id()));
        let good = "Żółta-Gra-2026-12-22_22-06-27";
        for name in [good, "-2026-12-22_22-06-27", "2026-12-22_22-06-27", "żżżżżżżżżżżżżż", "Gra-2026-12-2ż_22-06-27", "Bez-2026-12-22_22-06-28", "comparisons"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        let html = report::render(&session());
        std::fs::write(dir.join(good).join(format!("{good}.html")), &html).unwrap();
        let list = entries(&dir);
        assert_eq!(list.iter().map(Entry::label).collect::<Vec<_>>(), ["Żółta-Gra · 2026-12-22 22:06:27"]);
        assert!(save(&list[0], &list[0], &dir).unwrap().is_file());
        for cut in (0..html.len()).step_by(997).filter(|i| html.is_char_boundary(*i)) {
            let _ = render(&html[..cut], &html);
        }
        std::fs::write(&list[0].report, [0xFF, 0xFE, 0x00]).unwrap();
        assert!(save(&list[0], &list[0], &dir).is_err());
        assert!(entries(&dir.join("nie-ma")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

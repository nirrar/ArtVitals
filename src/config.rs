//! Konfiguracja overlaya zapisywana w `%APPDATA%\ArtVitals\config.toml`.
//!
//! Plik jest jedynym zrodlem prawdy: okno konfiguracji zapisuje do niego zmiany,
//! a reczna edycja pliku jest przeladowywana na zywo (patrz `overlay::watcher`).
//! Po wczytaniu wartosci sa walidowane (`sanitize`), wiec bledny plik nie wywroci aplikacji.
//! Zaleznosci: serde, toml.

use std::io::Write as _;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{LanguageSetting, tr};
use crate::metrics::Metric;

pub const APP_DIR_NAME: &str = "ArtVitals";
/// Poprzednia nazwa programu - konfiguracja jest stamtad przenoszona przy pierwszym starcie.
const LEGACY_APP_DIR_NAME: &str = "CraftGamingBoard";
pub const CONFIG_FILE_NAME: &str = "config.toml";

pub const MIN_WIDGET_SIZE: [f32; 2] = [90.0, 60.0];
/// Ile dodatkowych metryk mozna dolozyc do jednej karty.
pub const MAX_EXTRA_METRICS: usize = 4;
/// O tyle rosnie karta "Pasek" na kazda dodatkowa metryke (wiersz z dodatkowym paskiem).
pub const BAR_EXTRA_ROW_HEIGHT: f32 = 16.0;
/// O tyle rosnie karta "Wykres" na kazdy osobny wykres dodatkowej metryki
/// (pasek z etykieta i wartoscia + sam wykres + odstep).
pub const SEPARATE_CHART_HEIGHT: f32 = 40.0;
/// Wysokosc wiersza siatki wartosci pod naglowkiem karty "Wykres".
pub const VALUE_ROW_HEIGHT: f32 = 15.0;
/// Tyle dodatkowych wartosci miesci sie w prawej kolumnie naglowka; wiecej = siatka pod naglowkiem.
pub const HEADER_EXTRAS_MAX: usize = 2;
const MAX_WIDGET_SIZE: f32 = 2000.0;
/// Domyslne granatowe tlo karty.
pub const DEFAULT_CARD_BACKGROUND: [u8; 3] = [12, 22, 38];
/// Maksymalne powiekszenie tekstu kart (w punktach wzgledem tytulu karty).
pub const MAX_FONT_BOOST: u32 = 10;
/// Rozmiar tytulu karty przy skali 1 - od niego liczone jest powiekszenie "+N pt".
const BASE_TEXT_PT: f32 = 11.0;
/// Wysokosc paska z etykieta nad osobnym wykresem (czesc `SEPARATE_CHART_HEIGHT` zajeta tekstem).
pub const SEPARATE_CHART_STRIP: f32 = 12.0;

/// Biezaca skala tekstu kart (bity f32). Globalna, bo rozmiary kart liczone sa w wielu miejscach
/// bez dostepu do `Config`; ustawiana przez `Config::sanitize` i `Config::set_font_boost`.
static TEXT_SCALE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);

/// Mnoznik czcionek kart wynikajacy z `font_boost`.
pub fn text_scale() -> f32 {
    f32::from_bits(TEXT_SCALE_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn text_scale_for(boost: u32) -> f32 {
    (BASE_TEXT_PT + boost.min(MAX_FONT_BOOST) as f32) / BASE_TEXT_PT
}

fn set_text_scale(scale: f32) {
    // W testach (rownoleglych) globalna skala zostaje 1.0, zeby testy nie wplywaly na siebie.
    if !cfg!(test) {
        TEXT_SCALE_BITS.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    /// Wykres liniowy z wypelnieniem i historia.
    Graph,
    /// Okragly wskaznik (luk).
    Gauge,
    /// Poziomy pasek.
    Bar,
    /// Duza liczba z mini-wykresem pod spodem.
    Number,
    /// Lista wentylatorow i AIO z animowanymi wirnikami (tylko dla metryki `FanSpeed`).
    Fans,
    /// Kompaktowy pasek: wszystkie wartosci w jednym wierszu (wyglad w `StripStyle`).
    Strip,
    /// Ocena jednym rzutem oka: "Wszystko OK" albo najwazniejszy problem (tylko dla `Metric::Status`).
    Status,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 7] = [
        WidgetKind::Graph,
        WidgetKind::Gauge,
        WidgetKind::Bar,
        WidgetKind::Number,
        WidgetKind::Fans,
        WidgetKind::Strip,
        WidgetKind::Status,
    ];

    /// Czy typ karty pasuje do metryki: wentylatory i status maja wlasne typy, ktore nie pasuja
    /// do innych, a pasek kompaktowy pasuje do kazdej metryki poza statusem.
    pub fn fits(self, metric: Metric) -> bool {
        if self == WidgetKind::Status || metric == Metric::Status {
            return self == WidgetKind::Status && metric == Metric::Status;
        }
        if metric.is_state() {
            return matches!(self, WidgetKind::Number | WidgetKind::Strip);
        }
        self == WidgetKind::Strip || (self == WidgetKind::Fans) == (metric == Metric::FanSpeed)
    }

    /// Najmniejszy rozmiar karty - pasek kompaktowy jest duzo nizszy niz pozostale karty.
    pub fn min_size(self) -> [f32; 2] {
        match self {
            WidgetKind::Strip => [60.0, strip_height(STRIP_FONT_RANGE.0)],
            WidgetKind::Status => [120.0, 32.0],
            _ => MIN_WIDGET_SIZE,
        }
    }

    /// Typy kart dostepne dla metryki.
    pub fn for_metric(metric: Metric) -> Vec<WidgetKind> {
        Self::ALL.into_iter().filter(|k| k.fits(metric)).collect()
    }

    pub fn label(self) -> &'static str {
        match self {
            WidgetKind::Graph => tr("Wykres", "Graph"),
            WidgetKind::Gauge => tr("Wskaźnik", "Gauge"),
            WidgetKind::Bar => tr("Pasek", "Bar"),
            WidgetKind::Number => tr("Liczba", "Number"),
            WidgetKind::Fans => tr("Wentylatory", "Fans"),
            WidgetKind::Strip => tr("Kompaktowy", "Compact"),
            WidgetKind::Status => tr("Status", "Status"),
        }
    }

    /// Domyslny rozmiar przy biezacej skali tekstu.
    pub fn default_size(self) -> [f32; 2] {
        self.default_size_at(text_scale())
    }

    /// Domyslny rozmiar przy skali tekstu `ts`. Kazdy wymiar = czesc stala (marginesy, wykres)
    /// plus czesc zajeta tekstem, ktora rosnie z czcionka. Przy `ts` = 1:
    /// Wykres 200x92, Wskaznik 112x112, Pasek 200x80, Liczba 132x92.
    /// Pasek kompaktowy ma wlasny rozmiar czcionki (`StripStyle`), wiec nie rosnie z `ts`.
    pub fn default_size_at(self, ts: f32) -> [f32; 2] {
        // (stala szer., tekst szer., stala wys., tekst wys.)
        let (fw, tw, fh, th) = match self {
            // Naglowek 33 + stopka 12 to tekst; marginesy, odstepy i wykres stale.
            WidgetKind::Graph => (16.0, 184.0, 47.0, 45.0),
            // Wartosc wpisana w luk - caly wskaznik rosnie z tekstem.
            WidgetKind::Gauge => (16.0, 96.0, 16.0, 96.0),
            // Naglowek (tytul + wartosc) + pasek + stopka musza sie zmiescic bez nakladania.
            WidgetKind::Bar => (16.0, 184.0, 35.0, 45.0),
            WidgetKind::Number => (16.0, 116.0, 16.0, 76.0),
            // Naglowek + kilka wierszy wentylatorow (karta dopasowuje wiersze do wysokosci).
            WidgetKind::Fans => (16.0, 184.0, 16.0, 104.0),
            // Dwa wiersze: ocena i to, co ogranicza FPS.
            WidgetKind::Status => (16.0, 204.0, 14.0, 30.0),
            WidgetKind::Strip => return [260.0, strip_height(StripStyle::default().font_size)],
        };
        [fw + tw * ts, fh + th * ts]
    }
}

/// Ikona Phosphor w naglowku karty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetIcon {
    None,
    Cpu,
    Gpu,
    Memory,
    Thermometer,
    Fire,
    Gauge,
    Lightning,
    Fan,
    GameController,
    Timer,
    /// Dysk (transfer, aktywnosc).
    Disk,
    /// Siec.
    Network,
}

/// Jak pokazac dodatkowa metryke na karcie typu "Wykres".
/// Na pozostalych typach kart dodatki maja jeden styl (paski, pierscienie, kolumna).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtraChart {
    /// Sama wartosc z etykieta obok glownej liczby.
    Value,
    /// Dodatkowa linia na wykresie glownej metryki (w swojej skali).
    #[default]
    Line,
    /// Osobny maly wykres pod glownym.
    Separate,
}

impl ExtraChart {
    pub const ALL: [ExtraChart; 3] = [ExtraChart::Line, ExtraChart::Separate, ExtraChart::Value];

    pub fn label(self) -> &'static str {
        match self {
            ExtraChart::Value => tr("Tylko wartość", "Value only"),
            ExtraChart::Line => tr("Na wykresie głównym", "On main graph"),
            ExtraChart::Separate => tr("Osobny wykres", "Separate graph"),
        }
    }
}

/// Dodatkowa metryka karty. W pliku moze byc tez sama nazwa metryki (stary format) -
/// wtedy dostaje domyslny tryb `Line`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ExtraMetricRepr")]
pub struct ExtraMetric {
    pub metric: Metric,
    #[serde(default)]
    pub chart: ExtraChart,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ExtraMetricRepr {
    Plain(Metric),
    Full {
        metric: Metric,
        #[serde(default)]
        chart: ExtraChart,
    },
}

impl From<ExtraMetricRepr> for ExtraMetric {
    fn from(repr: ExtraMetricRepr) -> Self {
        match repr {
            ExtraMetricRepr::Plain(metric) => ExtraMetric { metric, chart: ExtraChart::default() },
            ExtraMetricRepr::Full { metric, chart } => ExtraMetric { metric, chart },
        }
    }
}

impl WidgetIcon {
    pub const ALL: [WidgetIcon; 13] = [
        WidgetIcon::None,
        WidgetIcon::Cpu,
        WidgetIcon::Gpu,
        WidgetIcon::Memory,
        WidgetIcon::Thermometer,
        WidgetIcon::Fire,
        WidgetIcon::Gauge,
        WidgetIcon::Lightning,
        WidgetIcon::Fan,
        WidgetIcon::GameController,
        WidgetIcon::Timer,
        WidgetIcon::Disk,
        WidgetIcon::Network,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WidgetIcon::None => tr("Brak", "None"),
            WidgetIcon::Cpu => tr("Procesor", "Processor"),
            WidgetIcon::Gpu => tr("Karta graficzna", "Graphics card"),
            WidgetIcon::Memory => tr("Pamięć", "Memory"),
            WidgetIcon::Thermometer => tr("Termometr", "Thermometer"),
            WidgetIcon::Fire => tr("Płomień", "Flame"),
            WidgetIcon::Gauge => tr("Licznik (zegary)", "Gauge (clocks)"),
            WidgetIcon::Lightning => tr("Błyskawica (moc)", "Lightning (power)"),
            WidgetIcon::Fan => tr("Wentylator", "Fan"),
            WidgetIcon::GameController => tr("Pad (FPS)", "Gamepad (FPS)"),
            WidgetIcon::Timer => tr("Stoper (czas klatki)", "Stopwatch (frame time)"),
            WidgetIcon::Disk => tr("Dysk", "Disk"),
            WidgetIcon::Network => tr("Sieć", "Network"),
        }
    }
}

/// Dolny pasek karty z dodatkowa informacja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetFooter {
    None,
    /// Min / sr. / max metryki glownej z historii.
    Stats,
    /// Pasek zajetosci VRAM z opisem `uzyte / calosc GB`.
    VramBar,
    /// Pasek segmentowy wartosci metryki glownej.
    Segments,
}

impl WidgetFooter {
    pub const ALL: [WidgetFooter; 4] = [
        WidgetFooter::None,
        WidgetFooter::Stats,
        WidgetFooter::VramBar,
        WidgetFooter::Segments,
    ];

    /// Czy stopka pasuje do karty z dana metryka glowna (pasek VRAM tylko na kartach GPU).
    pub fn fits(self, metric: Metric) -> bool {
        match self {
            WidgetFooter::None => true,
            WidgetFooter::VramBar => metric.device() == crate::metrics::Device::Gpu,
            WidgetFooter::Stats | WidgetFooter::Segments => !metric.is_state(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WidgetFooter::None => tr("Brak", "None"),
            WidgetFooter::Stats => tr("Min / śr. / max", "Min / avg / max"),
            WidgetFooter::VramBar => tr("Pasek VRAM", "VRAM bar"),
            WidgetFooter::Segments => tr("Pasek segmentowy", "Segmented bar"),
        }
    }
}

/// Zakres rozmiaru czcionki paska kompaktowego (pt).
pub const STRIP_FONT_RANGE: (f32, f32) = (9.0, 40.0);
/// Wysokosc paska kompaktowego jako wielokrotnosc czcionki (tekst + marginesy).
const STRIP_HEIGHT_PER_PT: f32 = 1.7;
/// Pasek kompaktowy miesci wiecej dodatkowych metryk niz zwykla karta.
pub const MAX_STRIP_EXTRA_METRICS: usize = 6;

/// Wysokosc paska kompaktowego dla czcionki `font_size`.
pub fn strip_height(font_size: f32) -> f32 {
    (font_size * STRIP_HEIGHT_PER_PT).round()
}

/// Czcionka pasujaca do wysokosci paska (odwrotnosc `strip_height`) - zmiana rozmiaru myszka.
pub fn strip_font_for_height(height: f32) -> f32 {
    (height / STRIP_HEIGHT_PER_PT).round().clamp(STRIP_FONT_RANGE.0, STRIP_FONT_RANGE.1)
}

/// Wyglad paska kompaktowego (`WidgetKind::Strip`). Kolor i krycie tla oraz kolor tytulu
/// (akcent) sa wspolne z kartami.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StripStyle {
    /// Rozmiar czcionki wartosci (pt); wysokosc paska wynika z niego.
    pub font_size: f32,
    /// Etykiety dodatkowych metryk (np. "GPU TEMP") przed wartoscia.
    pub show_labels: bool,
    /// Min i max metryki glownej z historii (strzalki w dol / w gore).
    pub show_min_max: bool,
    /// Pionowe kreski miedzy wartosciami.
    pub separators: bool,
    /// Maly wykres historii metryki glownej na koncu paska.
    pub sparkline: bool,
}

impl Default for StripStyle {
    fn default() -> Self {
        Self { font_size: 16.0, show_labels: true, show_min_max: false, separators: true, sparkline: false }
    }
}

/// Miejsce karty na ekranie: grupa przy rogu albo krawedzi, lub `Free` = wlasna pozycja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    #[default]
    Free,
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor {
    /// Miejsca grup (bez `Free`).
    pub const EDGES: [Anchor; 8] = [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ];

    /// Ekran podzielony na 3x3 pola, wierszami; srodkowe pole = ustawienie dowolne.
    pub const CELLS: [Anchor; 9] = [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Free,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ];

    /// Pole ekranu, w ktorym lezy punkt (poza ekranem - najblizsze).
    pub fn at(point: eframe::egui::Pos2, screen: eframe::egui::Rect) -> Self {
        let cell = |value: f32, start: f32, len: f32| (((value - start) / len * 3.0).floor() as i32).clamp(0, 2) as usize;
        Self::CELLS[cell(point.y, screen.top(), screen.height()) * 3 + cell(point.x, screen.left(), screen.width())]
    }

    /// Strona w poziomie i pionie: -1 = lewo/gora, 0 = srodek, 1 = prawo/dol.
    pub fn sides(self) -> (i8, i8) {
        match self {
            Anchor::Free => (0, 0),
            Anchor::TopLeft => (-1, -1),
            Anchor::Top => (0, -1),
            Anchor::TopRight => (1, -1),
            Anchor::Left => (-1, 0),
            Anchor::Right => (1, 0),
            Anchor::BottomLeft => (-1, 1),
            Anchor::Bottom => (0, 1),
            Anchor::BottomRight => (1, 1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Anchor::Free => tr("Dowolnie", "Anywhere"),
            Anchor::TopLeft => tr("Lewy górny róg", "Top left"),
            Anchor::Top => tr("Góra", "Top"),
            Anchor::TopRight => tr("Prawy górny róg", "Top right"),
            Anchor::Left => tr("Lewa krawędź", "Left edge"),
            Anchor::Right => tr("Prawa krawędź", "Right edge"),
            Anchor::BottomLeft => tr("Lewy dolny róg", "Bottom left"),
            Anchor::Bottom => tr("Dół", "Bottom"),
            Anchor::BottomRight => tr("Prawy dolny róg", "Bottom right"),
        }
    }
}

/// Jak ukladaja sie karty w grupie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupDirection {
    #[default]
    Column,
    Row,
    /// Wiersze po `GroupStyle::columns` kart.
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupStyle {
    pub direction: GroupDirection,
    /// Odstep miedzy kartami (pt).
    pub gap: f32,
    pub columns: u32,
}

impl Default for GroupStyle {
    fn default() -> Self {
        Self { direction: GroupDirection::Column, gap: 8.0, columns: 2 }
    }
}

impl GroupStyle {
    pub const GAP: (f32, f32) = (0.0, 64.0);
    pub const COLUMNS: (u32, u32) = (2, 6);

    /// Na srodku gornej i dolnej krawedzi karty stoja obok siebie, w pozostalych miejscach jedna pod druga.
    pub fn default_for(anchor: Anchor) -> Self {
        let direction = if matches!(anchor, Anchor::Top | Anchor::Bottom) { GroupDirection::Row } else { GroupDirection::Column };
        Self { direction, ..Self::default() }
    }
}

/// Ustawienia grupy w jednym miejscu ekranu.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GroupConfig {
    pub anchor: Anchor,
    #[serde(flatten)]
    pub style: GroupStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelTheme {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    pub id: u64,
    pub metric: Metric,
    /// Dodatkowe metryki z tego samego podzespolu (np. temperatura przy obciazeniu).
    pub extra: Vec<ExtraMetric>,
    /// Stary przelacznik "linie na wykresie" - tylko do odczytu; `false` zamienia sie w tryb `Value`.
    #[serde(rename = "plot_extra", skip_serializing)]
    pub legacy_plot_extra: Option<bool>,
    /// Stary format (jedna "druga wartosc") - tylko do odczytu, migrowany do `extra` w `sanitize`.
    #[serde(rename = "secondary", skip_serializing)]
    pub legacy_secondary: Option<Metric>,
    pub kind: WidgetKind,
    pub icon: WidgetIcon,
    pub footer: WidgetFooter,
    /// Grupa, do ktorej nalezy karta. Starsze pliki nie maja tego pola - karty zostaja dowolne.
    pub anchor: Anchor,
    /// Lewy gorny rog w punktach ekranu (logicznych, z uwzglednieniem skalowania DPI).
    /// Dla kart w grupie wyliczany przez `overlay::groups::arrange`.
    pub pos: [f32; 2],
    pub size: [f32; 2],
    /// Przypiety widget nie da sie przesunac ani zmienic jego rozmiaru w oknie konfiguracji.
    pub pinned: bool,
    /// Wlasny tytul; pusty = krotka nazwa metryki.
    pub title: String,
    pub accent: [u8; 3],
    pub warn_threshold: f32,
    pub crit_threshold: f32,
    /// Krycie tla karty 0..1 (0 = tylko sam wykres bez tla).
    pub background_opacity: f32,
    /// Kolor tla karty (RGB); ramka dobierana jest automatycznie.
    pub background_color: [u8; 3],
    pub show_title: bool,
    /// Karta "Wentylatory": identyfikatory ukrytych wentylatorow (`FanReading::id`, `gpu:fan`).
    pub hidden_fans: Vec<String>,
    /// Karta "Wentylatory": wlasne nazwy wentylatorow (id -> nazwa), np. "Pompa AIO" dla kanalu plyty.
    pub fan_labels: std::collections::BTreeMap<String, String>,
    /// Wyglad paska kompaktowego (uzywany tylko przez `WidgetKind::Strip`).
    pub strip: StripStyle,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self::new(1, Metric::CpuLoad, WidgetKind::Graph, [40.0, 40.0])
    }
}

impl WidgetConfig {
    pub fn new(id: u64, metric: Metric, kind: WidgetKind, pos: [f32; 2]) -> Self {
        let (warn, crit) = metric.default_thresholds();
        Self {
            id,
            metric,
            extra: Vec::new(),
            legacy_plot_extra: None,
            legacy_secondary: None,
            kind,
            icon: default_icon(metric),
            footer: WidgetFooter::None,
            anchor: Anchor::Free,
            pos,
            size: kind.default_size(),
            pinned: false,
            title: String::new(),
            accent: default_accent(metric),
            warn_threshold: warn,
            crit_threshold: crit,
            background_opacity: 0.82,
            background_color: DEFAULT_CARD_BACKGROUND,
            show_title: true,
            hidden_fans: Vec::new(),
            fan_labels: std::collections::BTreeMap::new(),
            strip: StripStyle::default(),
        }
    }

    pub fn with_extra(mut self, metric: Metric, chart: ExtraChart) -> Self {
        self.add_extra(metric, chart);
        self
    }

    pub fn has_extra(&self, metric: Metric) -> bool {
        self.extra.iter().any(|e| e.metric == metric)
    }

    /// Ile miejsca w pionie zajmuja dodatki na tej karcie (wiersze paskow / osobne wykresy).
    fn extra_rows_height(&self) -> f32 {
        self.extra_rows_height_at(text_scale())
    }

    /// Jak `extra_rows_height`, ale przy skali tekstu `ts` (wiersze z tekstem rosna z czcionka).
    fn extra_rows_height_at(&self, ts: f32) -> f32 {
        match self.kind {
            WidgetKind::Bar => BAR_EXTRA_ROW_HEIGHT * ts * self.extra.len() as f32,
            WidgetKind::Graph => {
                let separate_h = SEPARATE_CHART_HEIGHT + SEPARATE_CHART_STRIP * (ts - 1.0);
                separate_h * self.extra.iter().filter(|e| e.chart == ExtraChart::Separate).count() as f32
                    + VALUE_ROW_HEIGHT * ts * self.value_grid_rows() as f32
            }
            _ => 0.0,
        }
    }

    /// Rozmiar "wzorcowy" karty (domyslny + dodatki) przy skali tekstu `ts` -
    /// stosunek dwoch takich rozmiarow mowi, o ile przeskalowac karte po zmianie czcionki.
    fn content_size_at(&self, ts: f32) -> [f32; 2] {
        let [w, h] = self.kind.default_size_at(ts);
        [w, h + self.extra_rows_height_at(ts)]
    }

    /// Ile wierszy (po 2 wartosci) ma siatka wartosci pod naglowkiem karty "Wykres".
    /// Do 2 wartosci mieszcza sie w naglowku - wtedy siatki nie ma.
    pub fn value_grid_rows(&self) -> usize {
        if self.kind != WidgetKind::Graph {
            return 0;
        }
        let shown = self.extra.iter().filter(|e| e.chart != ExtraChart::Separate).count();
        if shown > HEADER_EXTRAS_MAX { shown.div_ceil(2) } else { 0 }
    }

    /// Zmienia dodatki i dopasowuje wysokosc karty, zeby nowe wiersze/wykresy sie zmiescily.
    fn edit_extras(&mut self, change: impl FnOnce(&mut Vec<ExtraMetric>)) {
        let before = self.extra_rows_height();
        change(&mut self.extra);
        let after = self.extra_rows_height();
        self.size[1] = (self.size[1] + after - before).max(self.kind.min_size()[1]);
    }

    /// Ile dodatkowych metryk miesci karta tego typu.
    pub fn max_extras(&self) -> usize {
        if self.kind == WidgetKind::Strip { MAX_STRIP_EXTRA_METRICS } else { MAX_EXTRA_METRICS }
    }

    pub fn add_extra(&mut self, metric: Metric, chart: ExtraChart) {
        if self.accepts_extra(metric) && !self.has_extra(metric) && self.extra.len() < self.max_extras() {
            let chart = if metric.is_state() { ExtraChart::Value } else { chart };
            self.edit_extras(|extra| extra.push(ExtraMetric { metric, chart }));
        }
    }

    pub fn remove_extra(&mut self, index: usize) {
        if index < self.extra.len() {
            self.edit_extras(|extra| {
                extra.remove(index);
            });
        }
    }

    pub fn set_extra_chart(&mut self, index: usize, chart: ExtraChart) {
        if index < self.extra.len() {
            self.edit_extras(|extra| extra[index].chart = chart);
        }
    }

    /// Zmiana typu karty: nowy domyslny rozmiar + miejsce na dodatki w nowym ukladzie.
    /// Pasek kompaktowy dostaje wysokosc z czcionki (szerokosc dopasowuje okno konfiguracji),
    /// a powrot z paska do karty usuwa dodatki z innych podzespolow i nadmiarowe.
    pub fn set_kind(&mut self, kind: WidgetKind) {
        self.kind = kind;
        self.drop_mismatched();
        self.size = kind.default_size();
        if kind == WidgetKind::Strip {
            self.size[1] = strip_height(self.strip.font_size);
        }
        self.size[1] += self.extra_rows_height();
    }

    /// Zmiana czcionki paska kompaktowego: wysokosc wg czcionki, szerokosc proporcjonalnie.
    pub fn set_strip_font(&mut self, font_size: f32) {
        let font_size = finite_or(font_size, 16.0).clamp(STRIP_FONT_RANGE.0, STRIP_FONT_RANGE.1);
        let ratio = font_size / self.strip.font_size.max(1.0);
        self.strip.font_size = font_size;
        if self.kind == WidgetKind::Strip {
            self.size[0] = (self.size[0] * ratio).clamp(self.kind.min_size()[0], MAX_WIDGET_SIZE);
            self.size[1] = strip_height(font_size);
        }
    }

    /// Dodatkowa metryka musi byc z tego samego podzespolu co glowna (karta CPU = tylko CPU).
    /// Pasek kompaktowy laczy dowolne metryki (np. GPU + RAM w jednym wierszu).
    pub fn accepts_extra(&self, metric: Metric) -> bool {
        metric != self.metric
            && metric != Metric::Status
            // Slowa nie da sie pokazac jako paska ani pierscienia.
            && !(metric.is_state() && matches!(self.kind, WidgetKind::Bar | WidgetKind::Gauge))
            && (self.kind == WidgetKind::Strip || metric.device() == self.metric.device())
    }

    /// Metryki, ktore jeszcze mozna dolozyc do karty.
    pub fn available_extra(&self) -> Vec<Metric> {
        if self.extra.len() >= self.max_extras() {
            return Vec::new();
        }
        Metric::ALL
            .into_iter()
            .filter(|m| self.accepts_extra(*m) && !self.has_extra(*m))
            .collect()
    }

    /// Usuwa wszystko, co nie pasuje do metryki glownej (po jej zmianie albo recznej edycji pliku).
    pub fn drop_mismatched(&mut self) {
        let primary = self.metric;
        let accepted: Vec<Metric> = Metric::ALL.into_iter().filter(|m| self.accepts_extra(*m)).collect();
        let max = self.max_extras();
        let mut seen = std::collections::HashSet::new();
        self.edit_extras(|extra| {
            extra.retain(|e| accepted.contains(&e.metric) && seen.insert(e.metric));
            for state in extra.iter_mut().filter(|e| e.metric.is_state()) {
                state.chart = ExtraChart::Value;
            }
            extra.truncate(max);
        });
        if !self.footer.fits(primary) {
            self.footer = if primary.is_state() { WidgetFooter::None } else { WidgetFooter::Stats };
        }
    }

    pub fn with_footer(mut self, footer: WidgetFooter) -> Self {
        self.footer = footer;
        self
    }

    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            self.metric.short_label()
        } else {
            self.title.trim()
        }
    }
}

pub fn default_accent(metric: Metric) -> [u8; 3] {
    match metric {
        Metric::CpuLoad => [72, 166, 255],
        Metric::CpuTemp => [255, 150, 72],
        Metric::GpuLoad => [120, 226, 84],
        Metric::GpuTemp => [255, 104, 112],
        Metric::VramUsage => [184, 132, 255],
        Metric::CpuClock => [100, 220, 210],
        Metric::CpuPower => [255, 214, 10],
        Metric::GpuHotspot => [255, 80, 80],
        Metric::GpuMemTemp => [236, 120, 200],
        Metric::GpuClock => [90, 210, 255],
        Metric::GpuMemClock => [150, 160, 255],
        Metric::GpuPower => [255, 196, 64],
        Metric::GpuFan => [170, 220, 120],
        Metric::CpuVoltage => [190, 160, 255],
        Metric::GpuVoltage => [255, 170, 210],
        Metric::GpuLimit => [255, 214, 120],
        // Zielony jak "wszystko dobrze" - pierwszy blad i tak zmienia liczbe na czerwona.
        Metric::WheaErrors => [120, 226, 84],
        Metric::Fps | Metric::FpsAvg => [120, 226, 84],
        Metric::FpsLow1 => [255, 196, 64],
        Metric::FpsLow01 => [255, 140, 66],
        Metric::FrameTime => [120, 226, 84],
        Metric::RamUsage | Metric::RamUsed => [64, 200, 255],
        Metric::FanSpeed => [90, 200, 255],
        Metric::DiskRead | Metric::DiskActive => [255, 170, 90],
        Metric::DiskWrite => [236, 120, 200],
        Metric::NetDown => [90, 210, 255],
        Metric::NetUp | Metric::Status => [120, 226, 84],
    }
}

pub fn default_icon(metric: Metric) -> WidgetIcon {
    match metric {
        Metric::CpuLoad => WidgetIcon::Cpu,
        Metric::GpuLoad => WidgetIcon::Gpu,
        Metric::VramUsage => WidgetIcon::Memory,
        Metric::CpuTemp | Metric::GpuTemp | Metric::GpuMemTemp => WidgetIcon::Thermometer,
        Metric::GpuHotspot => WidgetIcon::Fire,
        Metric::CpuClock | Metric::GpuClock | Metric::GpuMemClock | Metric::GpuLimit => WidgetIcon::Gauge,
        Metric::CpuPower | Metric::GpuPower | Metric::CpuVoltage | Metric::GpuVoltage => WidgetIcon::Lightning,
        Metric::WheaErrors => WidgetIcon::Fire,
        Metric::GpuFan => WidgetIcon::Fan,
        Metric::Fps | Metric::FpsAvg | Metric::FpsLow1 | Metric::FpsLow01 => WidgetIcon::GameController,
        Metric::FrameTime => WidgetIcon::Timer,
        Metric::RamUsage | Metric::RamUsed => WidgetIcon::Memory,
        Metric::FanSpeed => WidgetIcon::Fan,
        Metric::DiskRead | Metric::DiskWrite | Metric::DiskActive => WidgetIcon::Disk,
        Metric::NetDown | Metric::NetUp => WidgetIcon::Network,
        Metric::Status => WidgetIcon::None,
    }
}

/// Prog nieosiagalny dla obciazenia: GPU na 95-100% to w grze normalna praca, a nie problem.
const IGNORE_LOAD: f32 = 101.0;

impl WidgetConfig {
    /// Obciazenie GPU bez zoltego i czerwonego koloru - w ukladach, ktore maja ostrzegac tylko o problemach.
    pub fn without_load_warning(mut self) -> Self {
        (self.warn_threshold, self.crit_threshold) = (IGNORE_LOAD, IGNORE_LOAD);
        self
    }
}

/// Najdluzszy automatyczny limit nagrania (recznie wpisany w pliku) - 4 godziny.
const MAX_RECORD_SECONDS: u32 = 4 * 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Globalny skrot pokazujacy/ukrywajacy overlay w grze, format `ctrl+shift+H`.
    pub overlay_hotkey: String,
    /// Globalny skrot otwierajacy/zamykajacy okno konfiguracji, format `ctrl+shift+O`.
    pub settings_hotkey: String,
    /// Globalny skrot startu/stopu nagrywania sesji.
    pub record_hotkey: String,
    /// Globalny skrot przelaczajacy uklady kart w grze; pusty = wylaczony.
    pub layout_hotkey: String,
    /// Gotowe uklady (`LayoutPreset::key`) przelaczane skrotem, poza ukladem gry i wlasnym.
    pub layout_cycle: Vec<String>,
    /// Czy raz na dobe sprawdzac na GitHubie numer najnowszej wersji.
    pub check_updates: bool,
    /// Po ilu sekundach nagrywanie samo sie konczy (0 = dopiero po skrocie albo zamknieciu gry).
    pub record_seconds: u32,
    /// Czy okno konfiguracji ma sie otworzyc przy starcie programu.
    pub show_settings_on_start: bool,
    /// Wylacznik calego overlaya bez zamykania programu.
    pub overlay_visible: bool,
    pub sample_interval_ms: u64,
    pub history_seconds: u32,
    /// Z ilu ostatnich sekund liczony jest sredni FPS i 1% / 0.1% low.
    pub fps_stats_seconds: u32,
    /// Wyrownywanie klatek z generatora (DLSS/FSR Frame Generation) w statystykach i raporcie.
    pub frame_generation: bool,
    pub grid_size: f32,
    pub snap_to_grid: bool,
    /// Magnetyczne przyciaganie do krawedzi ekranu i innych widgetow.
    pub snap_to_edges: bool,
    pub snap_distance: f32,
    /// Odstep grup kart od krawedzi ekranu (pt).
    pub group_margin: f32,
    /// Podglad ekranu ze skroconym pustym miejscem (wieksze karty); wylaczony = proporcje monitora.
    pub preview_compact: bool,
    /// Czy przewodnik po programie zostal juz ukonczony albo pominiety.
    pub guide_seen: bool,
    /// Wersja programu, ktorej liste zmian uzytkownik juz widzial (`whats_new`).
    pub last_version: String,
    pub animations: bool,
    /// Globalny mnoznik krycia calego overlaya 0.1..1.
    pub overlay_opacity: f32,
    /// Powiekszenie tekstu kart 0..=MAX_FONT_BOOST pt (karty rosna razem z tekstem).
    pub font_boost: u32,
    pub panel_theme: PanelTheme,
    /// Plik zrzutu z gry (w katalogu konfiguracji) jako tlo podgladu ekranu; pusty = tlo domyslne.
    pub preview_background: String,
    /// Jezyk interfejsu: auto (wedlug Windows), pl, en.
    pub language: LanguageSetting,
    /// Dysk dla metryk dysku - nazwa instancji PDH (np. "0 C:"); pusty = suma wszystkich.
    pub disk: String,
    /// Karta sieciowa dla metryk sieci (nazwa, np. "Ethernet"); pusty = suma kart fizycznych.
    pub network_adapter: String,
    /// Zmienione ustawienia grup; brak wpisu = `GroupStyle::default_for`.
    // Plik sprzed grup nie moze dostac grup z domyslnego ukladu startowego.
    #[serde(default = "Vec::new")]
    pub groups: Vec<GroupConfig>,
    pub widgets: Vec<WidgetConfig>,
    /// Czy uklad kart zmienia sie sam po uruchomieniu znanej gry.
    pub game_layouts: bool,
    /// Gry (klucz jak w `GameLayout::game`), ktore maja uzywac glownego ukladu.
    pub disabled_games: Vec<String>,
    /// Wybrany gotowy uklad (`LayoutPreset::key`); pusty = wlasny uklad uzytkownika z `widgets`.
    pub setup: String,
    /// Uklady gier i gotowe uklady zmienione albo dodane przez uzytkownika; reszta pochodzi z szablonow.
    pub games: Vec<GameLayout>,
    /// Uklad pokazywany teraz w `widgets` i `groups` (w pliku pod nimi jest zawsze uklad glowny).
    #[serde(skip)]
    pub(crate) active: ActiveLayout,
}

/// Karty i grupy jednego ukladu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardLayout {
    pub widgets: Vec<WidgetConfig>,
    pub groups: Vec<GroupConfig>,
}

impl CardLayout {
    /// Uklad do porownan: pozycje kart w grupach sa wyliczane, wiec nie sa czescia ukladu.
    pub fn of(config: &Config) -> Self {
        let mut widgets = config.widgets.clone();
        for widget in widgets.iter_mut().filter(|w| w.anchor != Anchor::Free) {
            widget.pos = [0.0, 0.0];
        }
        Self { widgets, groups: config.groups.clone() }
    }

    pub fn restore(self, config: &mut Config) {
        config.widgets = self.widgets;
        config.groups = self.groups;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameLayout {
    /// Klucz szablonu z `games::GAMES`, `LayoutPreset::key` albo nazwa pliku exe gry.
    pub game: String,
    pub groups: Vec<GroupConfig>,
    pub widgets: Vec<WidgetConfig>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ActiveLayout {
    /// `None` = uklad glowny.
    game: Option<String>,
    /// Uklad glowny odlozony na czas pokazywania ukladu gry.
    main: CardLayout,
    /// Szablon, z ktorego powstal uklad - bez zmian uzytkownika nie trafia do pliku.
    pristine: Option<CardLayout>,
}

/// Karty ukladu, ktory program dostarcza sam: gry albo gotowego.
fn template(key: &str) -> Option<CardLayout> {
    if let Some(setup) = LayoutPreset::by_key(key) {
        let (widgets, groups) = setup.build();
        return Some(CardLayout { widgets, groups });
    }
    crate::games::by_key(key).map(|game| CardLayout { widgets: game.cards(), groups: Vec::new() })
}

/// Nazwa ukladu do pokazania (dla wlasnych gier: plik bez rozszerzenia).
pub fn game_name(game: &str) -> &str {
    if let Some(setup) = LayoutPreset::by_key(game) {
        return setup.label();
    }
    crate::games::by_key(game).map_or_else(|| game.strip_suffix(".exe").unwrap_or(game), |g| g.name)
}

impl Default for Config {
    fn default() -> Self {
        Self {
            overlay_hotkey: "ctrl+shift+H".to_owned(),
            settings_hotkey: "ctrl+shift+O".to_owned(),
            record_hotkey: "ctrl+shift+F9".to_owned(),
            layout_hotkey: String::new(),
            layout_cycle: [LayoutPreset::GamePerformance, LayoutPreset::GpuOverclock].map(|p| p.key().to_owned()).to_vec(),
            check_updates: false,
            record_seconds: 0,
            show_settings_on_start: true,
            overlay_visible: true,
            sample_interval_ms: 1000,
            history_seconds: 60,
            fps_stats_seconds: 10,
            frame_generation: false,
            grid_size: 8.0,
            snap_to_grid: true,
            snap_to_edges: true,
            snap_distance: 10.0,
            group_margin: 16.0,
            preview_compact: true,
            guide_seen: false,
            last_version: String::new(),
            animations: true,
            overlay_opacity: 1.0,
            font_boost: 0,
            panel_theme: PanelTheme::Dark,
            preview_background: String::new(),
            language: LanguageSetting::Auto,
            disk: String::new(),
            network_adapter: String::new(),
            groups: vec![GroupConfig {
                anchor: Anchor::TopLeft,
                style: GroupStyle { direction: GroupDirection::Row, ..GroupStyle::default() },
            }],
            widgets: default_widgets(),
            game_layouts: true,
            disabled_games: Vec::new(),
            setup: String::new(),
            games: Vec::new(),
            active: ActiveLayout::default(),
        }
    }
}

/// Nowa karta z sensownymi dodatkami: obciazenie od razu z temperatura,
/// GPU z paskiem VRAM, reszta ze statystykami min/sr/max.
pub fn suggested_widget(id: u64, metric: Metric, kind: WidgetKind, pos: [f32; 2]) -> WidgetConfig {
    // Typ musi pasowac do metryki (wentylatory = tylko karta "Wentylatory").
    let kind = if kind.fits(metric) { kind } else { WidgetKind::for_metric(metric)[0] };
    let widget = WidgetConfig::new(id, metric, kind, pos);
    let widget = match metric {
        Metric::CpuLoad => widget.with_extra(Metric::CpuTemp, ExtraChart::Line),
        Metric::GpuLoad => widget.with_extra(Metric::GpuTemp, ExtraChart::Line),
        // Karta FPS od razu ze srednia i 1% low (jak w popularnych overlayach).
        Metric::Fps => widget
            .with_extra(Metric::FpsAvg, ExtraChart::Value)
            .with_extra(Metric::FpsLow1, ExtraChart::Value),
        // Karta RAM: procent zajetosci + ile GB uzyte.
        Metric::RamUsage => widget.with_extra(Metric::RamUsed, ExtraChart::Value),
        // Dysk i siec: odczyt z zapisem / pobieranie z wysylaniem na jednym wykresie.
        Metric::DiskRead => widget.with_extra(Metric::DiskWrite, ExtraChart::Line),
        Metric::NetDown => widget.with_extra(Metric::NetUp, ExtraChart::Line),
        _ => widget,
    };
    // Pasek kompaktowy w jednym wierszu miesci wiecej: zegar przy CPU, VRAM przy GPU.
    let widget = match (metric, kind) {
        (Metric::CpuLoad, WidgetKind::Strip) => widget.with_extra(Metric::CpuClock, ExtraChart::Value),
        (Metric::GpuLoad, WidgetKind::Strip) => widget.with_extra(Metric::VramUsage, ExtraChart::Value),
        _ => widget,
    };
    let footer = match (metric, kind) {
        (_, WidgetKind::Gauge | WidgetKind::Fans | WidgetKind::Strip | WidgetKind::Status) => WidgetFooter::None,
        (Metric::GpuLoad, _) => WidgetFooter::VramBar,
        (metric, _) if metric.is_state() => WidgetFooter::None,
        _ => WidgetFooter::Stats,
    };
    widget.with_footer(footer)
}

/// Krok przelaczania ukladow skrotem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutStep {
    /// Uklad gry, a poza nia wlasny.
    Auto,
    Own,
    Setup(LayoutPreset),
}

/// Gotowy uklad do wyboru w oknie konfiguracji.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutPreset {
    /// Jeden wiersz paskow na srodku gornej krawedzi.
    Minimal,
    /// Cztery wykresy jeden pod drugim.
    Column,
    /// Siatka CPU/GPU, FPS i paski pamieci w trzech rogach.
    Full,
    /// Co ogranicza wydajnosc gry.
    GamePerformance,
    GpuOverclock,
    GpuUndervolt,
    CpuOverclock,
    CpuUndervolt,
    RamTest,
}

impl LayoutPreset {
    pub const EVERYDAY: [LayoutPreset; 3] = [LayoutPreset::Minimal, LayoutPreset::Column, LayoutPreset::Full];
    /// Uklady do konkretnych zadan, z opisem, na co patrzec.
    pub const TUNING: [LayoutPreset; 6] = [
        LayoutPreset::GamePerformance,
        LayoutPreset::GpuOverclock,
        LayoutPreset::GpuUndervolt,
        LayoutPreset::CpuOverclock,
        LayoutPreset::CpuUndervolt,
        LayoutPreset::RamTest,
    ];

    pub fn all() -> impl Iterator<Item = LayoutPreset> {
        Self::EVERYDAY.into_iter().chain(Self::TUNING)
    }

    /// Klucz w `config.toml`. Przedrostek odroznia uklad od gry (dwukropek nie moze byc w nazwie pliku exe).
    pub fn key(self) -> &'static str {
        match self {
            LayoutPreset::Minimal => "setup:minimal",
            LayoutPreset::Column => "setup:column",
            LayoutPreset::Full => "setup:full",
            LayoutPreset::GamePerformance => "setup:game_performance",
            LayoutPreset::GpuOverclock => "setup:gpu_overclock",
            LayoutPreset::GpuUndervolt => "setup:gpu_undervolt",
            LayoutPreset::CpuOverclock => "setup:cpu_overclock",
            LayoutPreset::CpuUndervolt => "setup:cpu_undervolt",
            LayoutPreset::RamTest => "setup:ram_test",
        }
    }

    pub fn by_key(key: &str) -> Option<Self> {
        Self::all().find(|p| p.key() == key)
    }

    /// Uklad do testow zostaje takze w grze z wlasnym ukladem - po to sie go wybiera.
    pub fn overrides_games(self) -> bool {
        Self::TUNING.contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            LayoutPreset::Minimal => tr("Minimalny", "Minimal"),
            LayoutPreset::Column => tr("Kolumna", "Column"),
            LayoutPreset::Full => tr("Pełny", "Full"),
            LayoutPreset::GamePerformance => tr("Wydajność gry", "Game performance"),
            LayoutPreset::GpuOverclock => tr("Podkręcanie karty graficznej", "GPU overclocking"),
            LayoutPreset::GpuUndervolt => tr("Undervolting karty graficznej", "GPU undervolting"),
            LayoutPreset::CpuOverclock => tr("Podkręcanie procesora", "CPU overclocking"),
            LayoutPreset::CpuUndervolt => tr("Undervolting procesora", "CPU undervolting"),
            LayoutPreset::RamTest => tr("Test podkręconego RAM-u", "RAM overclock testing"),
        }
    }

    /// Na co patrzec przy tym zadaniu (pusty dla ukladow codziennych).
    pub fn hint(self) -> &'static str {
        match self {
            LayoutPreset::Minimal | LayoutPreset::Column | LayoutPreset::Full => "",
            LayoutPreset::GamePerformance => tr(
                "GPU blisko 100% to normalna praca - wydajność ogranicza karta. Gdy GPU jest wyraźnie niżej, a FPS za niski, ogranicza procesor albo limit FPS. 1% low dużo niższe od średniej i skoki czasu klatki to zacięcia: sprawdź, czy nie kończy się VRAM lub RAM i czy dysk nie jest zajęty.",
                "GPU near 100% is normal - the card is the limit. If the GPU is clearly lower and FPS is too low, the CPU or an FPS cap is the limit. 1% low far below the average and frame time spikes mean stutter: check whether VRAM or RAM is running out and whether the disk is busy.",
            ),
            LayoutPreset::GpuOverclock => tr(
                "Zegar powinien trzymać się wysoko pod obciążeniem. „GPU LIMIT” mówi, co go trzyma: Moc (podnieś limit mocy), Temp. (popraw chłodzenie) albo Napięcie (karta doszła do swojej granicy). Po podkręceniu pamięci patrz na FPS: gdy przestaje rosnąć albo spada, pamięć poprawia błędy i zegar jest za wysoki.",
                "The clock should stay high under load. \"GPU LIMIT\" shows what holds it back: Power (raise the power limit), Temp. (improve cooling) or Voltage (the card has reached its ceiling). After overclocking memory watch FPS: when it stops growing or falls, the memory is correcting errors and the clock is too high.",
            ),
            LayoutPreset::GpuUndervolt => tr(
                "Cel: niższe napięcie i moc przy tym samym zegarze i FPS. Zegar ma stać równo na ustawionym punkcie krzywej. Porównaj 1% low sprzed zmiany i po niej. Zawieszenie gry albo restart sterownika oznacza za niskie napięcie.",
                "The goal: lower voltage and power at the same clock and FPS. The clock should sit steadily at the chosen curve point. Compare 1% low before and after. A game crash or driver reset means the voltage is too low.",
            ),
            LayoutPreset::CpuOverclock => tr(
                "Pod pełnym obciążeniem zegar nie powinien spadać. Gdy spada przy wysokiej temperaturze lub mocy, procesor się ogranicza. Licznik WHEA musi zostać na 0 - nawet jeden błąd oznacza niestabilne ustawienie.",
                "Under full load the clock should not drop. If it drops at a high temperature or power, the CPU is throttling. The WHEA counter must stay at 0 - even one error means the settings are unstable.",
            ),
            LayoutPreset::CpuUndervolt => tr(
                "Cel: niższa temperatura i moc bez utraty zegara. Testuj też w spoczynku i lekkim obciążeniu, bo tam za niskie napięcie często wychodzi najpierw. Licznik WHEA musi zostać na 0. Wynik testu też porównaj, bo zegar może wyglądać dobrze mimo gorszej wydajności.",
                "The goal: lower temperature and power without losing clock speed. Test at idle and light load too, as too low a voltage often shows up there first. The WHEA counter must stay at 0. Compare benchmark scores as well, because the clock can look fine while performance drops.",
            ),
            LayoutPreset::RamTest => tr(
                "Overlay nie zastąpi testu pamięci: uruchom TestMem5, Karhu albo podobny i patrz na licznik WHEA - ma zostać na 0. Test powinien zająć prawie cały RAM. W grze porównaj 1% i 0.1% low, bo tam szybszy RAM widać najbardziej. Temperatury modułów RAM ArtVitals nie mierzy.",
                "The overlay doesn't replace a memory test: run TestMem5, Karhu or similar and watch the WHEA counter - it must stay at 0. The test should fill almost all RAM. In games compare 1% and 0.1% low, where faster RAM shows the most. ArtVitals doesn't measure RAM module temperatures.",
            ),
        }
    }

    /// Karty i ustawienia grup. Paski kompaktowe trzeba jeszcze dopasowac do tresci.
    pub fn build(self) -> (Vec<WidgetConfig>, Vec<GroupConfig>) {
        use Anchor::{BottomRight, Top, TopLeft, TopRight};
        use Metric::*;
        use WidgetKind::{Graph, Number, Strip};
        let suggested = |metric, kind, anchor| (suggested_widget(0, metric, kind, [0.0, 0.0]), anchor);
        // Wykres z metrykami dodatkowymi jako wartosci i z min / sr. / max w stopce.
        let detailed = |metric, extra: &[Metric]| {
            let widget = WidgetConfig::new(0, metric, Graph, [0.0, 0.0]).with_footer(WidgetFooter::Stats);
            (extra.iter().fold(widget, |w, m| w.with_extra(*m, ExtraChart::Value)), TopLeft)
        };
        let errors = || (WidgetConfig::new(0, WheaErrors, Number, [0.0, 0.0]), TopLeft);
        let fps = || detailed(Fps, &[FpsAvg, FpsLow1, FpsLow01]);

        let cards = match self {
            LayoutPreset::Minimal => [Fps, CpuLoad, GpuLoad].map(|m| suggested(m, Strip, Top)).to_vec(),
            LayoutPreset::Column => [Fps, CpuLoad, GpuLoad, RamUsage].map(|m| suggested(m, Graph, TopLeft)).to_vec(),
            LayoutPreset::Full => vec![
                suggested(CpuLoad, Graph, TopLeft),
                suggested(GpuLoad, Graph, TopLeft),
                suggested(CpuTemp, Graph, TopLeft),
                suggested(GpuTemp, Graph, TopLeft),
                suggested(Fps, Graph, TopRight),
                suggested(RamUsage, Strip, BottomRight),
                suggested(DiskRead, Strip, BottomRight),
                suggested(NetDown, Strip, BottomRight),
            ],
            LayoutPreset::GamePerformance => {
                let mut memory = WidgetConfig::new(0, VramUsage, Strip, [0.0, 0.0]);
                for metric in [RamUsage, DiskActive] {
                    memory.add_extra(metric, ExtraChart::Value);
                }
                vec![
                    fps(),
                    detailed(FrameTime, &[]),
                    (detailed(GpuLoad, &[GpuTemp, GpuClock]).0.without_load_warning(), TopLeft),
                    detailed(CpuLoad, &[CpuTemp, CpuClock]),
                    (memory, TopLeft),
                ]
            }
            LayoutPreset::GpuOverclock => vec![
                // Dodatki trafiaja do siatki pod liczba - przy dwoch szerokie "10.5 GHz" gubi podpis.
                detailed(GpuClock, &[GpuMemClock, GpuVoltage, GpuLoad, GpuLimit]),
                detailed(GpuPower, &[GpuFan]),
                detailed(GpuTemp, &[GpuHotspot, GpuMemTemp]),
                fps(),
            ],
            LayoutPreset::GpuUndervolt => vec![
                detailed(GpuVoltage, &[GpuLoad]),
                detailed(GpuClock, &[GpuLimit]),
                detailed(GpuPower, &[GpuTemp, GpuHotspot]),
                fps(),
            ],
            LayoutPreset::CpuOverclock => vec![
                detailed(CpuClock, &[CpuLoad]),
                detailed(CpuVoltage, &[]),
                detailed(CpuTemp, &[]),
                detailed(CpuPower, &[]),
                errors(),
            ],
            LayoutPreset::CpuUndervolt => vec![
                detailed(CpuVoltage, &[CpuLoad]),
                detailed(CpuClock, &[]),
                detailed(CpuPower, &[CpuTemp]),
                errors(),
            ],
            LayoutPreset::RamTest => vec![
                errors(),
                detailed(RamUsage, &[RamUsed]),
                detailed(CpuTemp, &[CpuPower, CpuLoad]),
                fps(),
                detailed(FrameTime, &[]),
            ],
        };
        let widgets = cards.into_iter().zip(1..).map(|((mut widget, anchor), id)| {
            widget.id = id;
            widget.anchor = anchor;
            widget
        });
        let groups = if self == LayoutPreset::Full {
            let style = GroupStyle { direction: GroupDirection::Grid, ..GroupStyle::default() };
            vec![GroupConfig { anchor: TopLeft, style }]
        } else {
            Vec::new()
        };
        (widgets.collect(), groups)
    }
}

/// Domyslny uklad: dwie karty w rzedzie w lewym gornym rogu ekranu.
fn default_widgets() -> Vec<WidgetConfig> {
    let mut cpu = suggested_widget(1, Metric::CpuLoad, WidgetKind::Graph, [16.0, 16.0]);
    let gpu_x = cpu.pos[0] + cpu.size[0] + 8.0;
    let mut gpu = suggested_widget(2, Metric::GpuLoad, WidgetKind::Graph, [gpu_x, 16.0]);
    cpu.anchor = Anchor::TopLeft;
    gpu.anchor = Anchor::TopLeft;
    vec![cpu, gpu]
}

impl Config {
    pub fn history_len(&self) -> usize {
        let samples = (self.history_seconds as u64 * 1000) / self.sample_interval_ms.max(1);
        samples.clamp(2, 3600) as usize
    }

    pub fn sensor_timing(&self) -> crate::sensors::SensorTiming {
        crate::sensors::SensorTiming {
            interval_ms: self.sample_interval_ms,
            history_len: self.history_len(),
            fps_window_ms: u64::from(self.fps_stats_seconds) * 1000,
            frame_generation: self.frame_generation,
            disk: self.disk.clone(),
            network_adapter: self.network_adapter.clone(),
        }
    }

    /// Zmienia powiekszenie tekstu i dopasowuje rozmiar kazdej karty: rosnie tylko o miejsce
    /// zajete przez tekst, wiec wykresy i marginesy zachowuja proporcje, a reczny rozmiar
    /// (wiekszy/mniejszy od domyslnego) zostaje zachowany proporcjonalnie.
    pub fn set_font_boost(&mut self, boost: u32) {
        let boost = boost.min(MAX_FONT_BOOST);
        let (old, new) = (text_scale_for(self.font_boost), text_scale_for(boost));
        for widget in self.all_layouts().flat_map(|(widgets, _)| widgets) {
            let (before, after) = (widget.content_size_at(old), widget.content_size_at(new));
            for (axis, min_size) in widget.kind.min_size().into_iter().enumerate() {
                let resized = widget.size[axis] * after[axis] / before[axis];
                widget.size[axis] = finite_or(resized, min_size).clamp(min_size, MAX_WIDGET_SIZE);
            }
        }
        self.font_boost = boost;
        set_text_scale(new);
    }

    /// Ustawia globalny jezyk interfejsu wedlug pola `language` (dziala od razu).
    pub fn apply_language(&self) {
        crate::i18n::set_current(self.language.resolve());
    }

    pub fn group_style(&self, anchor: Anchor) -> GroupStyle {
        self.groups.iter().find(|g| g.anchor == anchor).map_or_else(|| GroupStyle::default_for(anchor), |g| g.style)
    }

    pub fn set_group_style(&mut self, anchor: Anchor, style: GroupStyle) {
        match self.groups.iter_mut().find(|g| g.anchor == anchor) {
            Some(group) => group.style = style,
            None => self.groups.push(GroupConfig { anchor, style }),
        }
    }

    pub fn next_widget_id(&self) -> u64 {
        self.widgets.iter().map(|w| w.id).max().unwrap_or(0) + 1
    }

    /// Doprowadza wartosci do sensownych zakresow - plik moze byc edytowany recznie.
    pub fn sanitize(&mut self) {
        self.sample_interval_ms = self.sample_interval_ms.clamp(250, 10_000);
        self.history_seconds = self.history_seconds.clamp(10, 600);
        self.fps_stats_seconds = self.fps_stats_seconds.clamp(2, 120);
        self.record_seconds = self.record_seconds.min(MAX_RECORD_SECONDS);
        self.grid_size = finite_or(self.grid_size, 8.0).clamp(2.0, 64.0);
        self.snap_distance = finite_or(self.snap_distance, 10.0).clamp(0.0, 64.0);
        self.overlay_opacity = finite_or(self.overlay_opacity, 1.0).clamp(0.1, 1.0);
        self.group_margin = finite_or(self.group_margin, 16.0).clamp(0.0, 200.0);
        // Rozmiary kart w pliku sa juz zapisane dla tej czcionki - tylko ustawiamy skale.
        self.font_boost = self.font_boost.min(MAX_FONT_BOOST);
        set_text_scale(text_scale_for(self.font_boost));
        self.apply_language();

        self.games.retain(|g| !g.game.trim().is_empty());
        if LayoutPreset::by_key(&self.setup).is_none() {
            self.setup.clear();
        }
        self.layout_cycle.retain(|key| LayoutPreset::by_key(key).is_some());
        for (widgets, groups) in self.all_layouts() {
            sanitize_groups(groups);
            sanitize_widgets(widgets);
        }
    }

    /// Uklad widoczny teraz, odlozony glowny i zapisane uklady gier.
    fn all_layouts(&mut self) -> impl Iterator<Item = (&mut Vec<WidgetConfig>, &mut Vec<GroupConfig>)> {
        let main = &mut self.active.main;
        let pristine = self.active.pristine.iter_mut().map(|l| (&mut l.widgets, &mut l.groups));
        [(&mut self.widgets, &mut self.groups), (&mut main.widgets, &mut main.groups)]
            .into_iter()
            .chain(pristine)
            .chain(self.games.iter_mut().map(|g| (&mut g.widgets, &mut g.groups)))
    }

    /// Uklad, ktory ma byc widoczny, gdy dziala gra `game` z wlasnym ukladem (`None` = bez takiej gry).
    pub fn wanted_layout(&self, game: Option<String>) -> Option<String> {
        let setup = LayoutPreset::by_key(&self.setup);
        match game {
            Some(game) if !setup.is_some_and(LayoutPreset::overrides_games) => Some(game),
            _ => setup.map(|s| s.key().to_owned()),
        }
    }

    /// Nastepny uklad dla skrotu: automatyczny -> wlasny (gdy dziala gra z ukladem `game`) -> wybrane gotowe -> od nowa.
    /// `own_forced` = w grze pokazywany jest teraz uklad wlasny zamiast ukladu gry.
    pub fn next_layout(&self, game: bool, own_forced: bool) -> LayoutStep {
        let mut steps = vec![LayoutStep::Auto];
        if game {
            steps.push(LayoutStep::Own);
        }
        steps.extend(LayoutPreset::all().filter(|p| self.layout_cycle.iter().any(|key| key == p.key())).map(LayoutStep::Setup));
        let current = match LayoutPreset::by_key(&self.setup) {
            Some(setup) => LayoutStep::Setup(setup),
            None if own_forced && game => LayoutStep::Own,
            None => LayoutStep::Auto,
        };
        // Uklad spoza listy (wybrany w oknie) wraca do automatycznego.
        steps.iter().position(|step| *step == current).map_or(LayoutStep::Auto, |i| steps[(i + 1) % steps.len()])
    }

    /// Klucz gry albo gotowego ukladu, ktory jest teraz pokazywany; `None` = uklad glowny.
    pub fn active_game(&self) -> Option<&str> {
        self.active.game.as_deref()
    }

    /// Klucz ukladu dla programu `exe`: gra z szablonu albo dodana przez uzytkownika.
    pub fn game_for_exe(&self, exe: &str) -> Option<String> {
        crate::games::by_exe(exe).map(|g| g.key.to_owned()).or_else(|| {
            self.games.iter().find(|g| g.game.eq_ignore_ascii_case(exe)).map(|g| g.game.clone())
        })
    }

    /// Przelacza `widgets` i `groups` na uklad gry (`None` = glowny), zapamietujac dotychczasowy.
    /// Zwraca `true`, gdy karty powstaly z szablonu - trzeba je dopasowac do tresci
    /// i wywolac `mark_pristine`.
    pub fn show_layout(&mut self, game: Option<&str>) -> bool {
        if self.active.game.as_deref() == game {
            return false;
        }
        if let Some(current) = self.active.game.take() {
            let layout = CardLayout { widgets: std::mem::take(&mut self.widgets), groups: std::mem::take(&mut self.groups) };
            std::mem::take(&mut self.active.main).restore(self);
            self.store_game(current, layout);
        }
        let Some(game) = game else { return false };
        self.active.main = CardLayout { widgets: std::mem::take(&mut self.widgets), groups: std::mem::take(&mut self.groups) };
        self.active.game = Some(game.to_owned());
        self.active.pristine = None;
        if let Some(saved) = self.games.iter().find(|g| g.game == game) {
            self.widgets = saved.widgets.clone();
            self.groups = saved.groups.clone();
            return false;
        }
        match template(game) {
            Some(layout) => layout.restore(self),
            None => self.widgets = crate::games::glance_cards(Anchor::TopLeft, (60.0, 30.0)),
        }
        true
    }

    fn store_game(&mut self, game: String, layout: CardLayout) {
        let mut shown = Config { widgets: layout.widgets, groups: layout.groups, ..Default::default() };
        if self.active.pristine.take().is_some_and(|p| p == CardLayout::of(&shown)) {
            return;
        }
        let entry = GameLayout { game, widgets: std::mem::take(&mut shown.widgets), groups: std::mem::take(&mut shown.groups) };
        match self.games.iter_mut().find(|g| g.game == entry.game) {
            Some(saved) => *saved = entry,
            None => self.games.push(entry),
        }
    }

    /// Uznaje obecne karty za nietkniety szablon gry. Gra spoza szablonow jest zapisywana zawsze.
    pub fn mark_pristine(&mut self) {
        let from_template = self.has_template();
        self.active.pristine = from_template.then(|| CardLayout::of(self));
    }

    /// Czy pokazywany uklad rozni sie od szablonu.
    pub fn is_customised(&self) -> bool {
        self.active.game.is_some() && self.active.pristine.as_ref().is_none_or(|p| *p != CardLayout::of(self))
    }

    /// Czy pokazywany uklad ma wersje z programu, do ktorej mozna wrocic.
    pub fn has_template(&self) -> bool {
        self.active.game.as_deref().is_some_and(|key| template(key).is_some())
    }

    /// Usuwa zapisane zmiany pokazywanego ukladu i wraca do glownego.
    pub fn forget_active_game(&mut self) -> Option<String> {
        let game = self.active.game.clone()?;
        self.show_layout(None);
        self.games.retain(|g| g.game != game);
        Some(game)
    }
}

fn sanitize_groups(groups: &mut Vec<GroupConfig>) {
    let mut seen = std::collections::HashSet::new();
    groups.retain(|g| g.anchor != Anchor::Free && seen.insert(g.anchor));
    for group in groups {
        group.style.gap = finite_or(group.style.gap, 8.0).clamp(GroupStyle::GAP.0, GroupStyle::GAP.1);
        group.style.columns = group.style.columns.clamp(GroupStyle::COLUMNS.0, GroupStyle::COLUMNS.1);
    }
}

fn sanitize_widgets(widgets: &mut [WidgetConfig]) {
    let mut seen_ids = std::collections::HashSet::new();
    let mut next_id = widgets.iter().map(|w| w.id).max().unwrap_or(0) + 1;
    for widget in widgets {
        // Zduplikowane id psuja zaznaczanie i przeciaganie, wiec nadajemy nowe.
        if !seen_ids.insert(widget.id) {
            widget.id = next_id;
            seen_ids.insert(next_id);
            next_id += 1;
        }
        for (axis, min_size) in widget.kind.min_size().into_iter().enumerate() {
            widget.pos[axis] = finite_or(widget.pos[axis], 0.0).clamp(-MAX_WIDGET_SIZE, 10_000.0);
            widget.size[axis] = finite_or(widget.size[axis], min_size).clamp(min_size, MAX_WIDGET_SIZE);
        }
        widget.background_opacity = finite_or(widget.background_opacity, 0.55).clamp(0.0, 1.0);
        widget.warn_threshold = finite_or(widget.warn_threshold, 75.0);
        widget.crit_threshold = finite_or(widget.crit_threshold, 90.0);
        // Krytyczny prog lezy "dalej" niz ostrzezenie: wyzej dla temperatur, nizej dla FPS.
        let reversed = if widget.metric.higher_is_worse() {
            widget.crit_threshold < widget.warn_threshold
        } else {
            widget.crit_threshold > widget.warn_threshold
        };
        if reversed {
            std::mem::swap(&mut widget.warn_threshold, &mut widget.crit_threshold);
        }
        // Wedlug znakow, nie bajtow - ciecie w srodku litery (np. polskiej) konczy program.
        if let Some((end, _)) = widget.title.char_indices().nth(MAX_TITLE_CHARS) {
            widget.title.truncate(end);
        }
        if !widget.kind.fits(widget.metric) {
            widget.set_kind(WidgetKind::for_metric(widget.metric)[0]);
        }
        // Migracja starego pola `secondary` + porzadki w liscie dodatkowych metryk.
        if let Some(legacy) = widget.legacy_secondary.take()
            && !widget.has_extra(legacy)
        {
            widget.extra.insert(0, ExtraMetric { metric: legacy, chart: ExtraChart::Line });
        }
        if widget.legacy_plot_extra.take() == Some(false) {
            for extra in &mut widget.extra {
                extra.chart = ExtraChart::Value;
            }
        }
        widget.drop_mismatched();
        // Wysokosc paska kompaktowego zawsze wynika z czcionki.
        let font = finite_or(widget.strip.font_size, 16.0).clamp(STRIP_FONT_RANGE.0, STRIP_FONT_RANGE.1);
        widget.strip.font_size = font;
        if widget.kind == WidgetKind::Strip {
            widget.size[1] = strip_height(font);
        }
    }
}

impl Config {
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        let mut saved = self.clone();
        saved.show_layout(None);
        toml::to_string_pretty(&saved)
    }

    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        let mut config: Config = toml::from_str(text)?;
        config.sanitize();
        Ok(config)
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// Najdluzszy tytul karty - tyle znakow przyjmuje tez pole w oknie konfiguracji.
pub const MAX_TITLE_CHARS: usize = 64;

/// Zmienna srodowiskowa wymuszajaca katalog konfiguracji (testy, kilka profili).
const CONFIG_DIR_ENV: &str = "ARTVITALS_CONFIG_DIR";

/// Katalog konfiguracji i logu. Wersja portable: folder z plikiem exe, jesli da sie w nim pisac
/// (np. pendrive, Pulpit); inaczej (np. Program Files) `%APPDATA%\ArtVitals`.
/// Wyznaczany raz na uruchomienie, zeby config i log nie rozjechaly sie miedzy katalogami.
pub fn config_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(resolve_config_dir).clone()
}

fn appdata_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join(name))
}

fn resolve_config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV) {
        return PathBuf::from(dir);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from));
    if let Some(dir) = exe_dir.filter(|dir| is_writable(dir)) {
        return dir;
    }
    appdata_dir(APP_DIR_NAME).unwrap_or_else(|| PathBuf::from("."))
}

/// Czy w katalogu da sie utworzyc plik (probny plik jest od razu usuwany).
fn is_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".artvitals-write-test");
    let created = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
    if created {
        let _ = std::fs::remove_file(&probe);
    }
    created
}

pub fn config_path() -> PathBuf {
    config_dir().join(CONFIG_FILE_NAME)
}

/// Wczytuje konfiguracje; przy braku pliku tworzy domyslna, przy bledzie
/// skladni zachowuje kopie zepsutego pliku i startuje z domyslnymi ustawieniami.
/// Gdy w katalogu konfiguracji nie ma jeszcze pliku, kopiuje go z poprzedniej lokalizacji:
/// `%APPDATA%\ArtVitals` (wersja sprzed portable), potem `%APPDATA%\CraftGamingBoard` (stara nazwa).
fn migrate_legacy_config(path: &std::path::Path) {
    if path.exists() {
        return;
    }
    let Some(legacy) = [APP_DIR_NAME, LEGACY_APP_DIR_NAME]
        .into_iter()
        .filter_map(appdata_dir)
        .map(|dir| dir.join(CONFIG_FILE_NAME))
        .find(|candidate| candidate.exists() && candidate != path)
    else {
        return;
    };
    let copied = std::fs::create_dir_all(config_dir()).and_then(|_| std::fs::copy(&legacy, path));
    match copied {
        Ok(_) => log::info!("Przeniesiono konfiguracje z {}", legacy.display()),
        Err(err) => log::warn!("Nie udalo sie przeniesc konfiguracji z {}: {err}", legacy.display()),
    }
}

pub fn load_or_create() -> Config {
    let path = config_path();
    migrate_legacy_config(&path);
    let can_replace = match load(&path) {
        Ok(config) => return config,
        Err(can_replace) => can_replace,
    };
    let config = Config::default();
    config.apply_language();
    if can_replace && let Err(err) = save(&config) {
        log::error!("Nie udalo sie zapisac domyslnej konfiguracji: {err}");
    }
    config
}

/// Wczytuje plik. `Err(true)` = mozna go zastapic domyslnym (nie istnieje albo ma juz kopie `.broken`).
fn load(path: &std::path::Path) -> Result<Config, bool> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            log::info!("Brak konfiguracji, tworze domyslna: {}", path.display());
            return Err(true);
        }
        Err(err) => {
            log::error!("Nie mozna odczytac {}: {err}", path.display());
            return Err(false);
        }
    };
    // Zly zapis znakow (np. UTF-16 z edytora) to taki sam blad pliku jak zla skladnia.
    let parsed = String::from_utf8(bytes).map_err(|err| err.to_string()).and_then(|text| Config::from_toml(&text).map_err(|err| err.to_string()));
    parsed.map_err(|err| {
        log::error!("Niepoprawny {}: {err}", path.display());
        let backup = path.with_extension("toml.broken");
        std::fs::copy(path, &backup).inspect_err(|err| log::warn!("Nie udalo sie zrobic kopii {}: {err}", backup.display())).is_ok()
    })
}

/// Zapisuje konfiguracje atomowo (plik tymczasowy + rename), zeby watcher
/// nigdy nie przeczytal polowy pliku. Zwraca zapisana tresc.
pub fn save(config: &Config) -> std::io::Result<String> {
    let text = config.to_toml().map_err(std::io::Error::other)?;
    let dir = config_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{CONFIG_FILE_NAME}.tmp"));
    // Dane na dysk przed podmiana - zawieszenie komputera (np. przy podkrecaniu) nie zostawi pustego pliku.
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, config_path())?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_through_toml() {
        let config = Config::default();
        let text = config.to_toml().unwrap();
        assert_eq!(Config::from_toml(&text).unwrap(), config);
    }

    #[test]
    fn sanitize_fixes_bad_values_and_duplicate_ids() {
        let text = r#"
            sample_interval_ms = 1
            overlay_opacity = 7.0
            [[widgets]]
            id = 3
            metric = "gpu_temp"
            kind = "gauge"
            size = [1.0, 99999.0]
            warn_threshold = 90.0
            crit_threshold = 70.0
            [[widgets]]
            id = 3
            metric = "cpu_load"
            kind = "bar"
        "#;
        let config = Config::from_toml(text).unwrap();
        assert_eq!(config.sample_interval_ms, 250);
        assert_eq!(config.overlay_opacity, 1.0);
        assert_eq!(config.widgets[0].size, [MIN_WIDGET_SIZE[0], MAX_WIDGET_SIZE]);
        assert!(config.widgets[0].warn_threshold < config.widgets[0].crit_threshold);
        assert_ne!(config.widgets[0].id, config.widgets[1].id);
    }

    #[test]
    fn legacy_secondary_migrates_to_extra_list() {
        let text = r#"
            [[widgets]]
            id = 1
            metric = "cpu_load"
            kind = "graph"
            secondary = "cpu_temp"
            extra = ["cpu_load", "cpu_temp", "cpu_temp"]
            plot_extra = false
        "#;
        let config = Config::from_toml(text).unwrap();
        assert_eq!(config.widgets[0].extra, vec![ExtraMetric { metric: Metric::CpuTemp, chart: ExtraChart::Value }]);
        assert!(!config.to_toml().unwrap().contains("plot_extra"));
        assert!(!config.to_toml().unwrap().contains("secondary"));
    }

    #[test]
    fn font_boost_grows_cards_by_text_only_and_roundtrips() {
        assert_eq!(WidgetKind::Graph.default_size_at(1.0), [200.0, 92.0]);
        assert_eq!(WidgetKind::Bar.default_size_at(1.0), [200.0, 80.0]);
        let widget = WidgetConfig::new(1, Metric::GpuLoad, WidgetKind::Graph, [0.0, 0.0])
            .with_extra(Metric::GpuClock, ExtraChart::Separate);
        let original = widget.size;
        let mut config = Config { widgets: vec![widget], ..Default::default() };
        config.set_font_boost(99);
        assert_eq!(config.font_boost, MAX_FONT_BOOST);
        let grown = config.widgets[0].size;
        assert!(grown[0] > original[0] && grown[1] > original[1]);
        // Wykres (czesc stala) nie rosnie, wiec karta rosnie wolniej niz czcionka.
        assert!(grown[1] / original[1] < text_scale_for(MAX_FONT_BOOST));
        config.set_font_boost(0);
        assert!((config.widgets[0].size[0] - original[0]).abs() < 0.01);
        assert!((config.widgets[0].size[1] - original[1]).abs() < 0.01);
    }

    #[test]
    fn layout_hotkey_cycles_and_returns_to_automatic() {
        let mut config = Config::default();
        assert!(config.layout_hotkey.is_empty());
        let (first, second) = (LayoutPreset::GamePerformance, LayoutPreset::GpuOverclock);
        assert_eq!(config.next_layout(false, false), LayoutStep::Setup(first));
        assert_eq!(config.next_layout(true, false), LayoutStep::Own);
        assert_eq!(config.next_layout(true, true), LayoutStep::Setup(first));
        config.setup = first.key().to_owned();
        assert_eq!(config.next_layout(true, false), LayoutStep::Setup(second));
        config.setup = second.key().to_owned();
        assert_eq!(config.next_layout(true, false), LayoutStep::Auto);
        config.setup = LayoutPreset::RamTest.key().to_owned();
        assert_eq!(config.next_layout(false, false), LayoutStep::Auto);
        config.setup.clear();
        config.layout_cycle.clear();
        assert_eq!(config.next_layout(false, false), LayoutStep::Auto);
    }

    #[test]
    fn state_metric_is_only_a_value() {
        let limit = suggested_widget(1, Metric::GpuLimit, WidgetKind::Graph, [0.0, 0.0]);
        assert_eq!((limit.kind, limit.footer), (WidgetKind::Number, WidgetFooter::None));
        let mut card = WidgetConfig::new(2, Metric::GpuClock, WidgetKind::Graph, [0.0, 0.0]).with_extra(Metric::GpuLimit, ExtraChart::Separate);
        assert_eq!(card.extra[0].chart, ExtraChart::Value);
        card.set_kind(WidgetKind::Gauge);
        assert!(card.extra.is_empty());
    }

    #[test]
    fn card_accepts_only_metrics_of_its_device() {
        let cpu = WidgetConfig::new(1, Metric::CpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        assert_eq!(
            cpu.available_extra(),
            vec![Metric::CpuTemp, Metric::CpuClock, Metric::CpuPower, Metric::CpuVoltage, Metric::WheaErrors]
        );
        let gpu = WidgetConfig::new(2, Metric::GpuTemp, WidgetKind::Bar, [0.0, 0.0]);
        assert!(gpu.available_extra().iter().all(|m| m.device() == crate::metrics::Device::Gpu));
        assert!(gpu.available_extra().contains(&Metric::GpuHotspot));

        let text = r#"
            [[widgets]]
            id = 1
            metric = "cpu_load"
            kind = "graph"
            footer = "vram_bar"
            extra = ["gpu_temp", "cpu_temp", "vram_usage"]
        "#;
        let config = Config::from_toml(text).unwrap();
        assert_eq!(config.widgets[0].extra.len(), 1);
        assert_eq!(config.widgets[0].extra[0].metric, Metric::CpuTemp);
        assert_eq!(config.widgets[0].footer, WidgetFooter::Stats);
    }

    #[test]
    fn extra_metrics_roundtrip_with_chart_mode_and_resize_card() {
        let mut widget = WidgetConfig::new(1, Metric::GpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        let base = widget.size[1];
        widget.add_extra(Metric::GpuClock, ExtraChart::Separate);
        assert_eq!(widget.size[1], base + SEPARATE_CHART_HEIGHT);
        widget.set_extra_chart(0, ExtraChart::Line);
        assert_eq!(widget.size[1], base);

        let mut config = Config { widgets: vec![widget], ..Default::default() };
        config.widgets[0].add_extra(Metric::GpuHotspot, ExtraChart::Separate);
        let back = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!(back.widgets[0].extra, config.widgets[0].extra);
    }

    #[test]
    fn many_value_extras_get_their_own_rows() {
        let mut widget = WidgetConfig::new(1, Metric::GpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        let base = widget.size[1];
        widget.add_extra(Metric::GpuTemp, ExtraChart::Value);
        widget.add_extra(Metric::GpuPower, ExtraChart::Line);
        assert_eq!(widget.value_grid_rows(), 0);
        widget.add_extra(Metric::GpuFan, ExtraChart::Value);
        assert_eq!(widget.value_grid_rows(), 2);
        assert_eq!(widget.size[1], base + 2.0 * VALUE_ROW_HEIGHT);
    }

    #[test]
    fn strip_mixes_devices_and_height_follows_font() {
        let mut widget = WidgetConfig::new(1, Metric::GpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        assert!(!widget.accepts_extra(Metric::RamUsed));
        widget.set_kind(WidgetKind::Strip);
        assert_eq!(widget.size[1], strip_height(StripStyle::default().font_size));
        widget.add_extra(Metric::GpuTemp, ExtraChart::Value);
        widget.add_extra(Metric::RamUsed, ExtraChart::Value);
        assert_eq!(widget.extra.len(), 2);
        // Dodatki nie zmieniaja wysokosci paska.
        assert_eq!(widget.size[1], strip_height(widget.strip.font_size));

        let width = widget.size[0];
        widget.set_strip_font(32.0);
        assert_eq!(widget.size[1], strip_height(32.0));
        assert!((widget.size[0] - width * 2.0).abs() < 0.01);
        assert_eq!(strip_font_for_height(widget.size[1]), 32.0);

        // Roundtrip przez plik zachowuje styl i metryki z roznych podzespolow.
        let config = Config { widgets: vec![widget.clone()], ..Default::default() };
        let back = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!(back.widgets[0], widget);

        // Powrot do zwyklej karty usuwa metryki innego podzespolu.
        widget.set_kind(WidgetKind::Graph);
        assert_eq!(widget.extra.iter().map(|e| e.metric).collect::<Vec<_>>(), vec![Metric::GpuTemp]);
        assert!(widget.size[1] >= MIN_WIDGET_SIZE[1]);
    }

    #[test]
    fn fps_thresholds_are_kept_in_falling_order() {
        let text = r#"
            [[widgets]]
            id = 1
            metric = "fps"
            kind = "number"
            warn_threshold = 30.0
            crit_threshold = 60.0
        "#;
        let config = Config::from_toml(text).unwrap();
        assert_eq!((config.widgets[0].warn_threshold, config.widgets[0].crit_threshold), (60.0, 30.0));
    }

    #[test]
    fn language_field_is_optional_and_roundtrips() {
        // Stary plik bez pola `language` -> auto.
        let old = Config::from_toml("grid_size = 16.0").unwrap();
        assert_eq!(old.language, LanguageSetting::Auto);
        let config = Config::from_toml("language = \"en\"").unwrap();
        assert_eq!(config.language, LanguageSetting::En);
        // sanitize ustawia biezacy jezyk (w testach - dla tego watku).
        assert_eq!(crate::i18n::current(), crate::i18n::Lang::En);
        assert!(config.to_toml().unwrap().contains("language = \"en\""));
        let config = Config::from_toml("language = \"pl\"").unwrap();
        assert_eq!(config.language, LanguageSetting::Pl);
        assert_eq!(crate::i18n::current(), crate::i18n::Lang::Pl);
    }

    #[test]
    fn old_layout_stays_free_and_groups_roundtrip() {
        let old = Config::from_toml("[[widgets]]\nid = 1\nmetric = \"fps\"\nkind = \"graph\"\npos = [300.0, 40.0]").unwrap();
        assert_eq!((old.widgets[0].anchor, old.widgets[0].pos), (Anchor::Free, [300.0, 40.0]));
        assert!(old.groups.is_empty());

        for preset in LayoutPreset::all() {
            let (widgets, groups) = preset.build();
            let config = Config { widgets, groups, ..Default::default() };
            assert_eq!(Config::from_toml(&config.to_toml().unwrap()).unwrap(), config);
        }
    }

    #[test]
    fn game_layout_is_saved_only_after_a_change() {
        let mut config = Config::default();
        let main = config.widgets.clone();
        assert!(config.show_layout(Some("cs2")));
        config.mark_pristine();
        assert_ne!(config.widgets, main);
        assert!(!config.is_customised());
        // W pliku pod `widgets` zostaje uklad glowny, a nietkniety szablon sie nie zapisuje.
        let saved = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!(saved.widgets, main);
        assert!(saved.games.is_empty());

        config.widgets.truncate(2);
        assert!(config.is_customised());
        let mut saved = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!((saved.widgets.len(), saved.games[0].widgets.len()), (main.len(), 2));
        assert!(!saved.show_layout(Some("cs2")));
        assert_eq!(saved.widgets.len(), 2);

        config.show_layout(Some("dota2"));
        config.mark_pristine();
        config.show_layout(None);
        assert_eq!(config.widgets, main);
        assert_eq!(config.games.len(), 1);

        config.show_layout(Some("cs2"));
        assert_eq!(config.forget_active_game().as_deref(), Some("cs2"));
        assert_eq!(config.widgets, main);
        assert!(config.games.is_empty());
    }

    #[test]
    fn setup_is_edited_separately_and_keeps_main_layout() {
        let mut config = Config::default();
        let main = config.widgets.clone();
        let key = LayoutPreset::GpuOverclock.key();
        config.setup = key.to_owned();
        assert!(config.show_layout(Some(key)));
        config.mark_pristine();
        config.widgets.truncate(1);

        // Po ponownym uruchomieniu: wlasne karty na miejscu, zmieniony gotowy uklad zapisany osobno.
        let mut saved = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!((&saved.widgets, saved.setup.as_str()), (&main, key));
        assert!(!saved.show_layout(Some(key)));
        assert_eq!(saved.widgets.len(), 1);
        saved.show_layout(None);
        assert_eq!(saved.widgets, main);
        assert!(Config::from_toml("setup = \"nieznany\"").unwrap().setup.is_empty());
    }

    #[test]
    fn test_setups_win_over_game_layouts() {
        let game = || Some("cs2".to_owned());
        let with = |setup: Option<LayoutPreset>| Config { setup: setup.map_or("", |s| s.key()).to_owned(), ..Default::default() };
        assert_eq!(with(None).wanted_layout(None), None);
        assert_eq!(with(None).wanted_layout(game()), game());
        let everyday = with(Some(LayoutPreset::Minimal));
        assert_eq!(everyday.wanted_layout(None).as_deref(), Some("setup:minimal"));
        assert_eq!(everyday.wanted_layout(game()), game());
        assert_eq!(with(Some(LayoutPreset::RamTest)).wanted_layout(game()).as_deref(), Some("setup:ram_test"));
    }

    #[test]
    fn own_game_is_found_by_exe() {
        let mut config = Config::default();
        assert_eq!(config.game_for_exe("CS2.exe").as_deref(), Some("cs2"));
        assert_eq!(config.game_for_exe("My.exe"), None);
        config.show_layout(Some("My.exe"));
        config.mark_pristine();
        config.show_layout(None);
        assert_eq!(config.game_for_exe("my.EXE").as_deref(), Some("My.exe"));
    }

    #[test]
    fn broken_groups_are_repaired() {
        let text = "[[groups]]\nanchor = \"top\"\ngap = 999.0\ncolumns = 0\n[[groups]]\nanchor = \"top\"\n[[groups]]\nanchor = \"free\"";
        let config = Config::from_toml(text).unwrap();
        assert_eq!(config.groups.len(), 1);
        assert_eq!((config.groups[0].style.gap, config.groups[0].style.columns), (GroupStyle::GAP.1, GroupStyle::COLUMNS.0));
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let config = Config::from_toml("grid_size = 16.0").unwrap();
        assert_eq!(config.grid_size, 16.0);
        assert_eq!(config.settings_hotkey, Config::default().settings_hotkey);
    }

    #[test]
    fn long_title_with_polish_letters_is_cut_safely() {
        let mut config = Config::default();
        config.widgets[0].title = "ż".repeat(100);
        config.widgets[1].title = format!("a{}", "ż".repeat(63));
        let back = Config::from_toml(&config.to_toml().unwrap()).unwrap();
        assert_eq!(back.widgets[0].title.chars().count(), MAX_TITLE_CHARS);
        // Tyle znakow przyjmuje pole w oknie - nic nie moze przepasc.
        assert_eq!(back.widgets[1].title, config.widgets[1].title);
    }

    #[test]
    fn unreadable_config_is_backed_up_before_replacing() {
        let dir = std::env::temp_dir().join(format!("artvitals-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CONFIG_FILE_NAME);
        assert_eq!(load(&path), Err(true));
        let utf16: Vec<u8> = "grid_size = 16.0".encode_utf16().flat_map(u16::to_le_bytes).chain([0xFF, 0xFE]).collect();
        for broken in [utf16.as_slice(), b"grid_size = = 1", &[0; 64]] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(load(&path), Err(true));
            assert_eq!(std::fs::read(path.with_extension("toml.broken")).unwrap(), broken);
        }
        std::fs::write(&path, "\u{feff}grid_size = 16.0").unwrap();
        assert_eq!(load(&path).map(|c| c.grid_size), Ok(16.0));
        // Katalog zamiast pliku = nie da sie odczytac; niczego nie nadpisujemy.
        assert_eq!(load(&dir), Err(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Prosty generator liczb (xorshift) - test ma byc powtarzalny.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    #[test]
    fn damaged_config_never_panics_and_repairs_once() {
        let mut full = Config::default();
        for (i, preset) in LayoutPreset::all().enumerate() {
            full.show_layout(Some(preset.key()));
            if i % 2 == 0 {
                full.mark_pristine();
            }
        }
        full.show_layout(None);
        let text = full.to_toml().unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let junk = ["nan", "inf", "-inf", "-1", "0", "1e38", "-1e38", "9223372036854775807", "\"\"", "\"gpu_limit\"", "\"strip\"", "\"status\"", "\"żółć\"", "[]", "true"];
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut accepted = 0;
        for _ in 0..300 {
            let mut damaged: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
            for _ in 0..=rng.below(4) {
                let at = rng.below(damaged.len());
                match rng.below(4) {
                    0 => drop(damaged.remove(at)),
                    1 => damaged.swap(at, 0),
                    _ => {
                        if let Some((key, _)) = damaged[at].clone().split_once(" = ") {
                            damaged[at] = format!("{key} = {}", junk[rng.below(junk.len())]);
                        }
                    }
                }
            }
            let Ok(config) = Config::from_toml(&damaged.join("\n")) else { continue };
            accepted += 1;
            let again = Config::from_toml(&config.to_toml().unwrap()).unwrap();
            assert_eq!(again, config);
        }
        assert!(accepted > 30, "za malo poprawnych plikow: {accepted}");
    }

    #[test]
    fn random_layout_switching_keeps_the_own_layout() {
        let mut config = Config { layout_cycle: LayoutPreset::all().map(|p| p.key().to_owned()).collect(), ..Config::default() };
        config.widgets[0].title = "Mój".to_owned();
        let own = CardLayout::of(&config);
        let games = [None, Some("cs2"), Some("My.exe")];
        let (mut game, mut forced) = (None, false);
        let mut rng = Rng(42);
        for step in 0..400 {
            match rng.below(6) {
                0 => (game, forced) = (games[rng.below(games.len())], false),
                1 if config.active_game().is_some() => config.widgets[0].title = format!("zmiana {step}"),
                2 if config.active_game().is_some() => drop(config.forget_active_game()),
                3 => config = Config::from_toml(&config.to_toml().unwrap()).unwrap(),
                _ => {
                    forced = false;
                    match config.next_layout(game.is_some(), forced) {
                        LayoutStep::Auto => config.setup.clear(),
                        LayoutStep::Own => (config.setup, forced) = (String::new(), true),
                        LayoutStep::Setup(setup) => config.setup = setup.key().to_owned(),
                    }
                }
            }
            let wanted = if forced { None } else { config.wanted_layout(game.map(str::to_owned)) };
            if config.show_layout(wanted.as_deref()) {
                config.mark_pristine();
            }
            let mut saved = Config::from_toml(&config.to_toml().unwrap()).unwrap();
            saved.show_layout(None);
            assert!(CardLayout::of(&saved) == own, "krok {step}");
        }
    }
}

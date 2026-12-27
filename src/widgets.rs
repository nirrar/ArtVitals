//! Rysowanie kart widgetow (wykres, wskaznik, pasek, liczba) prosto na Painterze egui.
//!
//! Styl: polprzezroczysta granatowa karta z cienka ramka, duza kolorowa wartosc,
//! opcjonalna druga wartosc z prawej, wykres z gradientowym wypelnieniem i stopka.
//! Wszystkie wymiary i czcionki skaluja sie wspolczynnikiem `scale` liczonym
//! z rozmiaru karty wzgledem domyslnego - mala karta = mniejsze elementy.
//! Czcionki i wiersze z tekstem dostaja dodatkowo powiekszenie tekstu z ustawien
//! (`text` = `scale` * `config::text_scale()`), a domyslny rozmiar karty rosnie razem z nim.
//! Kolor wartosci przechodzi plynnie od akcentu przez zolty do czerwieni wg progow widgetu.
//! Pasek kompaktowy (`WidgetKind::Strip`) to wyjatek: jeden wiersz z wlasnym rozmiarem
//! czcionki (`StripStyle::font_size`), bez skalowania z rozmiaru karty i bez `text_scale`.

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2,
};

use crate::config::{self, ExtraChart, SEPARATE_CHART_HEIGHT, WidgetConfig, WidgetFooter, WidgetIcon, WidgetKind};
use crate::health;
use crate::i18n::tr;
use crate::metrics::{Device, GpuLimit, Metric};
use crate::sensors::SensorData;

const CARD_FILL: Color32 = Color32::from_rgb(12, 22, 38);
const CARD_BORDER: Color32 = Color32::from_rgb(70, 98, 136);
const PLOT_FILL: Color32 = Color32::from_rgb(8, 16, 28);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 242, 250);
const TEXT_MUTED: Color32 = Color32::from_rgb(140, 158, 182);
const WARN_COLOR: Color32 = Color32::from_rgb(255, 196, 64);
const OK_COLOR: Color32 = Color32::from_rgb(120, 226, 84);
const CRIT_COLOR: Color32 = Color32::from_rgb(255, 72, 72);

/// Wartosci gotowe do narysowania (ewentualnie juz animowane przez wywolujacego).
pub struct WidgetValues {
    pub primary: Option<f32>,
    /// Dodatkowe metryki karty w kolejnosci z konfiguracji.
    pub extras: Vec<(Metric, Option<f32>)>,
    /// Karta "Wentylatory": kat obrotu wirnika (rad) dla kolejnych wierszy `fan_rows`.
    pub fan_angles: Vec<f32>,
}

pub struct PaintContext<'a> {
    pub painter: &'a Painter,
    pub data: &'a SensorData,
    /// Globalny mnoznik krycia overlaya.
    pub opacity: f32,
    /// Docelowa liczba probek historii (szerokosc osi X wykresu).
    pub history_len: usize,
    /// Powiekszenie: 1.0 na overlayu, mniej w podgladzie okna konfiguracji.
    pub zoom: f32,
}

pub fn accent_color(widget: &WidgetConfig) -> Color32 {
    let [r, g, b] = widget.accent;
    Color32::from_rgb(r, g, b)
}

/// Kolor wartosci zalezny od progow - plynne przejscie zamiast skoku.
pub fn value_color(widget: &WidgetConfig, value: f32) -> Color32 {
    let accent = accent_color(widget);
    if widget.metric.is_state() {
        return state_color(value).unwrap_or(accent);
    }
    // Dla metryk "nizej = gorzej" (FPS) odwracamy znak - wtedy ta sama logika dziala dla obu kierunkow.
    let sign = if widget.metric.higher_is_worse() { 1.0 } else { -1.0 };
    let (value, warn, crit) = (value * sign, widget.warn_threshold * sign, widget.crit_threshold * sign);
    let fade = ((crit - warn) * 0.25).max(1.0);
    if value >= crit {
        CRIT_COLOR
    } else if value >= warn {
        let t = ((value - warn) / (crit - warn).max(0.01)).clamp(0.0, 1.0);
        WARN_COLOR.lerp_to_gamma(CRIT_COLOR, t * t)
    } else if value > warn - fade {
        accent.lerp_to_gamma(WARN_COLOR, (value - (warn - fade)) / fade)
    } else {
        accent
    }
}

/// Tlo i ramka karty: ramka to rozjasniony kolor tla (dla domyslnego granatu - oryginalna ramka).
fn card_colors(background: [u8; 3]) -> (Color32, Color32) {
    if background == config::DEFAULT_CARD_BACKGROUND {
        return (CARD_FILL, CARD_BORDER);
    }
    let fill = Color32::from_rgb(background[0], background[1], background[2]);
    (fill, fill.lerp_to_gamma(Color32::from_rgb(150, 180, 220), 0.45))
}

fn alpha(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity.clamp(0.0, 1.0))
}

/// Limit temperatury to jedyny powod, na ktory warto zareagowac - reszta jest normalna praca karty.
fn state_color(value: f32) -> Option<Color32> {
    (GpuLimit::from_value(value) == GpuLimit::Thermal).then_some(WARN_COLOR)
}

/// Kolor dodatkowej metryki - wg jej domyslnych progow (karta ma progi tylko dla glownej).
fn extra_color(metric: Metric, value: Option<f32>) -> Color32 {
    let Some(v) = value else { return TEXT_MUTED };
    // Pelne obciazenie GPU to normalna praca gry, a dodatkowa metryka nie ma wlasnych progow do zmiany.
    if metric == Metric::GpuLoad {
        return TEXT_PRIMARY;
    }
    if metric.is_state() {
        return state_color(v).unwrap_or(TEXT_PRIMARY);
    }
    let (warn, crit) = metric.default_thresholds();
    let sign = if metric.higher_is_worse() { 1.0 } else { -1.0 };
    let (v, warn, crit) = (v * sign, warn * sign, crit * sign);
    if v >= crit {
        CRIT_COLOR
    } else if v >= warn {
        WARN_COLOR
    } else {
        TEXT_PRIMARY
    }
}

fn extra_text(metric: Metric, value: Option<f32>) -> String {
    match value {
        Some(v) => metric.display_text(v),
        None => "—".to_owned(),
    }
}

/// Dodatkowa wartosc do wyswietlenia; `legend` = metryka ma linie na wykresie glownym,
/// wiec przed etykieta rysujemy kropke w kolorze tej linii.
#[derive(Clone, Copy)]
struct ExtraValue {
    metric: Metric,
    value: Option<f32>,
    legend: bool,
}

/// Etykieta (+ kropka legendy) i wartosc w jednej linii; rysuje od prawej krawedzi.
/// Etykieta, ktora weszlaby na glowna wartosc (lewo od `min_left`), jest pomijana -
/// zostaje sama wartosc (np. szeroka jednostka "MB/s" przy duzej liczbie).
fn paint_extra_line(pc: &PaintContext<'_>, right: Pos2, extra: ExtraValue, value_size: f32, scale: f32, min_left: f32) {
    let op = pc.opacity;
    let value_rect = pc.painter.text(
        right,
        Align2::RIGHT_CENTER,
        extra_text(extra.metric, extra.value),
        FontId::proportional(value_size),
        alpha(extra_color(extra.metric, extra.value), op),
    );
    let label_font = FontId::proportional(9.0 * scale);
    let label_width =
        pc.painter.layout_no_wrap(extra.metric.short_label().to_owned(), label_font.clone(), TEXT_MUTED).size().x;
    let label_right = value_rect.left() - 5.0 * scale;
    let legend_room = if extra.legend { 10.0 * scale } else { 0.0 };
    let label_rect = if label_right - label_width - legend_room >= min_left {
        pc.painter.text(pos2(label_right, right.y), Align2::RIGHT_CENTER, extra.metric.short_label(), label_font, alpha(TEXT_MUTED, op))
    } else {
        Rect::from_min_max(pos2(value_rect.left(), right.y), pos2(value_rect.left(), right.y))
    };
    if extra.legend {
        pc.painter.circle_filled(
            pos2(label_rect.left() - 5.0 * scale, right.y),
            2.6 * scale,
            alpha(metric_color(extra.metric), op),
        );
    }
}

/// Kolumna dodatkowych metryk wyrownana do prawej: jedna = na wysokosci glownej liczby,
/// kilka = wiersze od gory (tyle, ile sie zmiesci).
/// `min_left` - prawa krawedz glownej wartosci, na ktora etykiety nie moga wejsc.
fn paint_extras_column(pc: &PaintContext<'_>, area: Rect, extras: &[ExtraValue], value_center_y: f32, scale: f32, min_left: f32) {
    match extras {
        [] => {}
        [extra] => paint_extra_line(pc, pos2(area.right(), value_center_y), *extra, 12.0 * scale, scale, min_left),
        extras => {
            let line_h = 13.0 * scale;
            let max_lines = ((area.height() / line_h).floor() as usize).max(1);
            for (i, extra) in extras.iter().take(max_lines).enumerate() {
                let y = area.top() + line_h * (i as f32 + 0.5);
                paint_extra_line(pc, pos2(area.right(), y), *extra, 10.5 * scale, scale, min_left);
            }
        }
    }
}

/// Siatka wartosci (2 kolumny) pod naglowkiem - gdy dodatkow jest za duzo na kolumne w naglowku.
fn paint_value_grid(pc: &PaintContext<'_>, area: Rect, extras: &[ExtraValue], scale: f32) {
    let row_h = config::VALUE_ROW_HEIGHT * scale;
    let column_gap = 10.0 * scale;
    let column_w = (area.width() - column_gap) / 2.0;
    for (i, extra) in extras.iter().enumerate() {
        let (row, column) = (i / 2, i % 2);
        let left = area.left() + column as f32 * (column_w + column_gap);
        let y = area.top() + row_h * (row as f32 + 0.5);
        if y > area.bottom() {
            break;
        }
        let op = pc.opacity;
        let mut label_left = left;
        if extra.legend {
            pc.painter
                .circle_filled(pos2(left + 2.6 * scale, y), 2.6 * scale, alpha(metric_color(extra.metric), op));
            label_left += 8.0 * scale;
        }
        pc.painter.text(
            pos2(label_left, y),
            Align2::LEFT_CENTER,
            extra.metric.short_label(),
            FontId::proportional(9.0 * scale),
            alpha(TEXT_MUTED, op),
        );
        pc.painter.text(
            pos2(left + column_w, y),
            Align2::RIGHT_CENTER,
            extra_text(extra.metric, extra.value),
            FontId::proportional(10.5 * scale),
            alpha(extra_color(extra.metric, extra.value), op),
        );
    }
}

/// Dodatki pokazywane jako wartosci (bez osobnych wykresow) z informacja o legendzie.
fn value_extras(widget: &WidgetConfig, values: &WidgetValues) -> Vec<ExtraValue> {
    values
        .extras
        .iter()
        .zip(&widget.extra)
        .filter(|(_, extra)| widget.kind != WidgetKind::Graph || extra.chart != ExtraChart::Separate)
        .map(|((metric, value), extra)| ExtraValue {
            metric: *metric,
            value: *value,
            legend: widget.kind == WidgetKind::Graph && extra.chart == ExtraChart::Line,
        })
        .collect()
}

/// Sama liczba (zegary od 1 GHz juz w GHz); jednostke daje `display_unit`.
fn format_value(metric: Metric, value: Option<f32>) -> String {
    match value {
        Some(v) => metric.display(v).0,
        None => "—".to_owned(),
    }
}

/// Jednostka pasujaca do `format_value` (MHz albo GHz dla zegarow).
fn display_unit(metric: Metric, value: Option<f32>) -> &'static str {
    value.map_or_else(|| metric.unit(), |v| metric.display(v).1)
}

pub fn paint_widget(pc: &PaintContext<'_>, rect: Rect, widget: &WidgetConfig, values: &WidgetValues) {
    // Pasek kompaktowy ma wlasna czcionke i uklad - bez skalowania z rozmiaru karty.
    if widget.kind == WidgetKind::Strip {
        paint_strip_card(pc, rect, widget, values);
        return;
    }
    // Skala liczona z rozmiaru logicznego karty, a dopiero potem mnozona przez zoom,
    // zeby podglad w oknie konfiguracji wygladal jak pomniejszony overlay.
    // Domyslny rozmiar uwzglednia powiekszenie tekstu - karta dopasowana do czcionki ma base_scale 1.
    let ts = config::text_scale();
    let default = widget.kind.default_size_at(ts);
    // Karta "Wentylatory" ma wysokosc zalezna od liczby wierszy, wiec skale wyznacza tylko szerokosc.
    let height_ratio = if widget.kind == WidgetKind::Fans { f32::INFINITY } else { widget.size[1] / default[1] };
    let base_scale = (widget.size[0] / default[0]).min(height_ratio).clamp(0.6, 3.0);
    // `scale` - geometria (marginesy, wykresy, paski), `text` - czcionki i wiersze z tekstem.
    let scale = base_scale * pc.zoom;
    let text = scale * ts;
    let op = pc.opacity;
    let radius = CornerRadius::same((8.0 * scale).round().clamp(1.0, 20.0) as u8);

    if widget.background_opacity > 0.0 {
        let card_alpha = widget.background_opacity * op;
        let (fill, border) = card_colors(widget.background_color);
        pc.painter.rect_filled(rect, radius, alpha(fill, card_alpha));
        pc.painter.rect_stroke(rect, radius, Stroke::new(1.0, alpha(border, card_alpha * 0.8)), StrokeKind::Inside);
    }

    let inner = rect.shrink(8.0 * scale);
    match widget.kind {
        WidgetKind::Graph => paint_graph_card(pc, inner, widget, values, scale, text),
        WidgetKind::Number => paint_number_card(pc, inner, widget, values, scale, text),
        WidgetKind::Gauge => paint_gauge_card(pc, inner, widget, values, scale, text),
        WidgetKind::Bar => paint_bar_card(pc, inner, widget, values, scale, text),
        WidgetKind::Fans => paint_fans_card(pc, inner, widget, values, scale, text),
        WidgetKind::Status => paint_status_card(pc, inner, text),
        WidgetKind::Strip => {}
    }
}

/// Karta "Status": kolorowy znak z ocena, a pod nia kolejny problem albo to, co ogranicza FPS.
fn paint_status_card(pc: &PaintContext<'_>, rect: Rect, text: f32) {
    let op = pc.opacity;
    let problems = health::problems(pc.data);
    let (color, glyph, headline) = match problems.first() {
        None => (OK_COLOR, crate::icons::CHECK, tr("Wszystko OK", "All good").to_owned()),
        Some(p) => (if p.critical { CRIT_COLOR } else { WARN_COLOR }, crate::icons::WARNING, p.text.clone()),
    };
    let detail = match problems.len() {
        0 | 1 => health::limited_by(pc.data).unwrap_or(tr("FPS nie jest mierzony", "FPS isn't measured")).to_owned(),
        2 => problems[1].text.clone(),
        n => format!("{}  +{}", problems[1].text, n - 2),
    };
    let painter = pc.painter.with_clip_rect(rect.expand(2.0));
    let icon = 26.0 * text;
    let center = pos2(rect.left() + icon * 0.5, rect.center().y);
    painter.circle_filled(center, icon * 0.5, alpha(color, op * 0.22));
    painter.text(center, Align2::CENTER_CENTER, glyph, FontId::new(15.0 * text, crate::icons::icon_family()), alpha(color, op));
    let x = rect.left() + icon + 8.0 * text;
    painter.text(pos2(x, center.y - 7.5 * text), Align2::LEFT_CENTER, headline, FontId::proportional(14.5 * text), alpha(color, op));
    painter.text(pos2(x, center.y + 8.5 * text), Align2::LEFT_CENTER, detail, FontId::proportional(10.0 * text), alpha(TEXT_MUTED, op));
}

/// Margines z lewej i prawej paska kompaktowego (ulamek czcionki).
const STRIP_PADDING: f32 = 0.6;
/// Szerokosc mini-wykresu na koncu paska (ulamek czcionki).
const STRIP_SPARKLINE_WIDTH: f32 = 4.5;

/// Element paska kompaktowego; rozmiary podane jako ulamek czcionki paska,
/// wiec ten sam opis sluzy do rysowania (dowolny zoom) i do mierzenia szerokosci.
enum StripItem {
    Text { text: String, size: f32, color: Color32 },
    Icon { glyph: char, color: Color32 },
    /// Trojkat min (w dol) / max (w gore) przed wartoscia.
    Arrow { up: bool },
    Gap(f32),
    Separator,
    Sparkline,
}

/// Tekst wartosci w pasku: VRAM i RAM jako "uzyte/calosc GB" (gdy znana pojemnosc),
/// reszta jak na kartach. `worst_case` = najszersza mozliwa wartosc (do dopasowania szerokosci).
fn strip_value_text(data: &SensorData, metric: Metric, value: Option<f32>, worst_case: bool) -> (String, &'static str) {
    let capacity = match metric {
        Metric::VramUsage => data.vram_used_mb.zip(data.vram_total_mb).map(|(u, t)| (u / 1024.0, t / 1024.0)),
        Metric::RamUsed => value.zip(data.ram_total_gb),
        _ => None,
    };
    if let Some((used, total)) = capacity {
        let used = if worst_case { total } else { used };
        return (format!("{used:.1}/{total:.1}"), "GB");
    }
    if worst_case && metric.is_state() {
        let longest = GpuLimit::ALL.into_iter().map(GpuLimit::label).max_by_key(|label| label.chars().count());
        return (longest.unwrap_or_default().to_owned(), "");
    }
    let value = if worst_case { Some(value.unwrap_or(0.0).max(metric.range().1)) } else { value };
    match value {
        Some(v) => {
            let (number, unit) = metric.display(v);
            (number, unit.trim_start())
        }
        None => ("—".to_owned(), ""),
    }
}

/// Wartosc z jednostka (jednostka mniejsza, w tym samym kolorze).
fn push_strip_value(items: &mut Vec<StripItem>, (number, unit): (String, &'static str), color: Color32) {
    items.push(StripItem::Text { text: number, size: 1.0, color });
    if !unit.is_empty() {
        // Jednostki slowne (GHz, GB, W) z odstepem, symbole (%, °C) przyklejone do liczby.
        let spaced = unit.starts_with(|c: char| c.is_ascii_alphabetic());
        items.push(StripItem::Gap(if spaced { 0.12 } else { 0.03 }));
        items.push(StripItem::Text { text: unit.to_owned(), size: 0.62, color });
    }
}

/// Zawartosc paska: [ikona] tytul wartosc [min max] | dodatki | [mini-wykres].
fn strip_items(data: &SensorData, widget: &WidgetConfig, values: &WidgetValues, worst_case: bool) -> Vec<StripItem> {
    let style = &widget.strip;
    let accent = accent_color(widget);
    let mut items = Vec::new();
    if let Some(glyph) = crate::icons::glyph(widget.icon) {
        items.push(StripItem::Icon { glyph, color: accent });
        items.push(StripItem::Gap(0.3));
    }
    if widget.show_title {
        items.push(StripItem::Text { text: widget.display_title().to_owned(), size: 1.0, color: accent });
        items.push(StripItem::Gap(0.35));
    }
    let color = values.primary.map(|v| value_color(widget, v)).unwrap_or(TEXT_MUTED);
    push_strip_value(&mut items, strip_value_text(data, widget.metric, values.primary, worst_case), color);

    if style.show_min_max && !widget.metric.is_state() {
        let stats = if worst_case {
            let max = widget.metric.range().1;
            Some((max, max))
        } else {
            data.stats(widget.metric).map(|(min, _, max)| (min, max))
        };
        if let Some((min, max)) = stats {
            for (up, v) in [(false, min), (true, max)] {
                items.push(StripItem::Gap(if up { 0.15 } else { 0.4 }));
                items.push(StripItem::Arrow { up });
                items.push(StripItem::Text { text: widget.metric.display(v).0, size: 0.72, color: TEXT_MUTED });
            }
        }
    }

    for (metric, value) in &values.extras {
        if style.separators {
            items.push(StripItem::Separator);
        } else {
            items.push(StripItem::Gap(0.6));
        }
        if style.show_labels {
            items.push(StripItem::Text { text: metric.short_label().to_owned(), size: 0.85, color: metric_color(*metric) });
            items.push(StripItem::Gap(0.3));
        }
        let color = strip_extra_color(data, *metric, *value);
        push_strip_value(&mut items, strip_value_text(data, *metric, *value, worst_case), color);
    }

    if style.sparkline && !widget.metric.is_state() {
        items.push(if style.separators { StripItem::Separator } else { StripItem::Gap(0.6) });
        items.push(StripItem::Sparkline);
    }
    items
}

/// Kolor dodatku w pasku; RAM w GB (bez wlasnych progow) - wg zajetosci RAM w procentach.
fn strip_extra_color(data: &SensorData, metric: Metric, value: Option<f32>) -> Color32 {
    if metric == Metric::RamUsed && value.is_some() {
        return extra_color(Metric::RamUsage, Some(data.value(Metric::RamUsage).unwrap_or(0.0)));
    }
    extra_color(metric, value)
}

fn strip_font(size: f32, font: f32) -> FontId {
    FontId::proportional(size * font)
}

/// Szerokosc elementu paska przy czcionce `font` (px).
fn strip_item_width(painter: &Painter, item: &StripItem, font: f32) -> f32 {
    match item {
        StripItem::Text { text, size, color } => {
            painter.layout_no_wrap(text.clone(), strip_font(*size, font), *color).size().x
        }
        StripItem::Icon { glyph, color } => painter
            .layout_no_wrap(glyph.to_string(), FontId::new(font, crate::icons::icon_family()), *color)
            .size()
            .x,
        StripItem::Arrow { .. } => 0.5 * font,
        StripItem::Gap(gap) => gap * font,
        StripItem::Separator => 0.8 * font,
        StripItem::Sparkline => STRIP_SPARKLINE_WIDTH * font,
    }
}

/// Szerokosc paska mieszczaca najszersze mozliwe wartosci (przy zoomie 1) - przycisk
/// "Dopasuj szerokosc"; liczona na zapas, zeby ramka nie ucinala tekstu przy zmianie cyfr.
pub fn strip_fit_width(painter: &Painter, data: &SensorData, widget: &WidgetConfig, values: &WidgetValues) -> f32 {
    let font = widget.strip.font_size;
    let content: f32 = strip_items(data, widget, values, true)
        .iter()
        .map(|item| strip_item_width(painter, item, font))
        .sum();
    (content + 2.0 * STRIP_PADDING * font).ceil()
}

fn paint_strip_card(pc: &PaintContext<'_>, rect: Rect, widget: &WidgetConfig, values: &WidgetValues) {
    let op = pc.opacity;
    let font = widget.strip.font_size * pc.zoom;
    if widget.background_opacity > 0.0 {
        let card_alpha = widget.background_opacity * op;
        let (fill, border) = card_colors(widget.background_color);
        let radius = CornerRadius::same((rect.height() * 0.22).round().clamp(1.0, 20.0) as u8);
        pc.painter.rect_filled(rect, radius, alpha(fill, card_alpha));
        pc.painter.rect_stroke(rect, radius, Stroke::new(1.0, alpha(border, card_alpha * 0.8)), StrokeKind::Inside);
    }

    let painter = pc.painter.with_clip_rect(rect.shrink(1.0));
    let center_y = rect.center().y;
    // Dolna krawedz tekstu glownego; mniejsze napisy wyrownane do tej samej linii pisma.
    let text_bottom = center_y + font * 0.6;
    let mut x = rect.left() + STRIP_PADDING * font;
    for item in strip_items(pc.data, widget, values, false) {
        let width = strip_item_width(&painter, &item, font);
        match &item {
            StripItem::Text { text, size, color } => {
                let galley = painter.layout_no_wrap(text.clone(), strip_font(*size, font), alpha(*color, op));
                // Galeria ma zapas na litery z ogonkami proporcjonalny do czcionki - korekta, zeby
                // mniejszy tekst (jednostka) stal na tej samej linii co liczba.
                let y = text_bottom - galley.size().y - (1.0 - size) * font * 0.2;
                painter.galley(pos2(x, y), galley, TEXT_PRIMARY);
            }
            StripItem::Icon { glyph, color } => {
                let icon_rect = Rect::from_center_size(pos2(x + width * 0.5, center_y), Vec2::splat(font));
                painter.text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::new(font, crate::icons::icon_family()),
                    alpha(*color, op),
                );
            }
            StripItem::Arrow { up } => {
                let (cx, h, w) = (x + width * 0.5, font * 0.32, font * 0.2);
                let cy = text_bottom - font * 0.42;
                let points = if *up {
                    vec![pos2(cx, cy - h * 0.5), pos2(cx + w, cy + h * 0.5), pos2(cx - w, cy + h * 0.5)]
                } else {
                    vec![pos2(cx - w, cy - h * 0.5), pos2(cx + w, cy - h * 0.5), pos2(cx, cy + h * 0.5)]
                };
                painter.add(eframe::egui::Shape::convex_polygon(points, alpha(TEXT_MUTED, op), Stroke::NONE));
            }
            StripItem::Separator => {
                let half = font * 0.45;
                painter.vline(
                    x + width * 0.5,
                    (center_y - half)..=(center_y + half),
                    Stroke::new(1.0, alpha(TEXT_MUTED, op * 0.6)),
                );
            }
            StripItem::Sparkline => {
                let plot = Rect::from_min_max(
                    pos2(x, center_y - rect.height() * 0.3),
                    pos2(x + width, center_y + rect.height() * 0.3),
                );
                let accent = accent_color(widget);
                let clip = painter.with_clip_rect(plot.intersect(rect));
                for segment in history_segments(pc, plot, widget.metric) {
                    clip.line(segment, Stroke::new((1.2 * pc.zoom).max(1.0), alpha(accent, op)));
                }
            }
            StripItem::Gap(_) => {}
        }
        x += width;
    }
}

/// Rodzaj wiersza na karcie "Wentylatory" (wplywa na kolor i skale paska).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanRowKind {
    Pump,
    AioFan,
    Board,
    Gpu,
}

/// Jeden wiersz karty "Wentylatory" - wentylator plyty/AIO albo wentylator GPU.
#[derive(Debug, Clone)]
pub struct FanRow {
    pub id: String,
    pub name: String,
    pub kind: FanRowKind,
    pub rpm: Option<f32>,
    pub duty_pct: Option<f32>,
}

/// Identyfikator wiersza wentylatora GPU (do listy ukrytych w konfiguracji).
pub const GPU_FAN_ID: &str = "gpu:fan";
/// Wizualne spowolnienie wirnika - prawdziwe 1500 RPM to 25 obr./s, czego oko nie sledzi.
/// Przy 0.1 wirnik 1500 RPM robi 2.5 obrotu na sekunde, a roznice predkosci sa widoczne.
const ROTOR_VISUAL_SPEED: f32 = 0.1;
/// Najszybszy obrot animacji (rad/s), zeby szybkie pompy nie zamienialy sie w rozmyty krazek.
const ROTOR_MAX_RAD_S: f32 = 30.0;

/// Wiersze karty "Wentylatory": pompy i wentylatory AIO, plyta, na koncu wentylator GPU.
/// `widget` = pomija wentylatory ukryte na tej karcie; `None` = wszystkie (lista w ustawieniach).
pub fn fan_rows(data: &SensorData, widget: Option<&WidgetConfig>) -> Vec<FanRow> {
    use crate::sensors::fans::FanKind;
    let mut rows: Vec<FanRow> = data
        .fans
        .fans
        .iter()
        .map(|fan| FanRow {
            id: fan.id.clone(),
            name: fan.name.clone(),
            kind: match fan.kind {
                FanKind::Pump => FanRowKind::Pump,
                FanKind::AioFan => FanRowKind::AioFan,
                FanKind::Board => FanRowKind::Board,
            },
            rpm: fan.rpm,
            duty_pct: fan.duty_pct,
        })
        .collect();
    let gpu_fan_pct = data.value(Metric::GpuFan);
    if data.gpu_fan_rpm.is_some() || gpu_fan_pct.is_some() {
        rows.push(FanRow {
            id: GPU_FAN_ID.to_owned(),
            name: "GPU".to_owned(),
            kind: FanRowKind::Gpu,
            rpm: data.gpu_fan_rpm,
            duty_pct: gpu_fan_pct,
        });
    }
    if let Some(widget) = widget {
        rows.retain(|row| !widget.hidden_fans.contains(&row.id));
        for row in &mut rows {
            if let Some(label) = widget.fan_labels.get(&row.id).filter(|l| !l.trim().is_empty()) {
                row.name = label.trim().to_owned();
            }
        }
    }
    rows
}

/// Predkosc katowa animacji wirnika (rad/s). Bez RPM (np. wentylator GPU tylko z %) predkosc
/// jest szacowana z wypelnienia PWM - to tylko animacja, liczba RPM i tak pokazuje "—".
pub fn rotor_speed(rpm: Option<f32>, duty_pct: Option<f32>) -> f32 {
    let rpm = rpm.or(duty_pct.map(|duty| duty * 30.0)).unwrap_or(0.0).max(0.0);
    (rpm / 60.0 * std::f32::consts::TAU * ROTOR_VISUAL_SPEED).min(ROTOR_MAX_RAD_S)
}

/// Wysokosc karty "Wentylatory" mieszczacej `rows` wierszy przy skali tekstu `ts`.
pub fn fans_card_height(rows: usize, ts: f32) -> f32 {
    16.0 + (FANS_TITLE_H + FANS_ROW_H * rows.max(1) as f32) * ts
}

const FANS_TITLE_H: f32 = 17.0;
const FANS_ROW_H: f32 = 20.0;

fn fan_row_color(kind: FanRowKind) -> Color32 {
    match kind {
        FanRowKind::Pump => Color32::from_rgb(64, 190, 255),
        FanRowKind::AioFan => Color32::from_rgb(110, 220, 230),
        FanRowKind::Board => Color32::from_rgb(150, 200, 255),
        FanRowKind::Gpu => Color32::from_rgb(120, 226, 84),
    }
}

/// Gorna granica paska obrotow - pompy kreca sie szybciej niz wentylatory.
fn fan_row_max_rpm(kind: FanRowKind) -> f32 {
    if kind == FanRowKind::Pump { 4000.0 } else { 3000.0 }
}

fn paint_fans_card(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    text: f32,
) {
    let op = pc.opacity;
    let rows = fan_rows(pc.data, Some(widget));
    let mut top = area.top();
    if widget.show_title {
        let title_size = 11.0 * text;
        let mut title_left = area.left();
        if widget.icon != WidgetIcon::None {
            let icon_rect = Rect::from_min_size(area.left_top(), Vec2::splat(title_size * 1.25));
            paint_icon(pc.painter, icon_rect, widget.icon, alpha(accent_color(widget), op));
            title_left = icon_rect.right() + 5.0 * scale;
        }
        pc.painter.text(
            pos2(title_left, top),
            Align2::LEFT_TOP,
            widget.display_title(),
            FontId::proportional(title_size),
            alpha(TEXT_PRIMARY, op),
        );
        if let Some(liquid) = pc.data.fans.liquid_temp_c {
            let value = pc.painter.text(
                pos2(area.right(), top),
                Align2::RIGHT_TOP,
                format!("{liquid:.1}°C"),
                FontId::proportional(title_size),
                alpha(fan_row_color(FanRowKind::Pump), op),
            );
            pc.painter.text(
                pos2(value.left() - 5.0 * scale, value.center().y),
                Align2::RIGHT_CENTER,
                tr("CIECZ", "LIQUID"),
                FontId::proportional(9.0 * text),
                alpha(TEXT_MUTED, op),
            );
        }
        top += FANS_TITLE_H * text;
    }

    if rows.is_empty() {
        pc.painter.text(
            pos2(area.left(), top + 4.0 * scale),
            Align2::LEFT_TOP,
            tr("Brak wykrytych wentylatorów", "No fans detected"),
            FontId::proportional(9.5 * text),
            alpha(TEXT_MUTED, op),
        );
        return;
    }

    // Wiersze dzielą dostepna wysokosc, ale nie rosna ponad 1.6x domyslnej wysokosci.
    let available = (area.bottom() - top).max(0.0);
    let max_rows = ((available / (FANS_ROW_H * text * 0.75)).floor() as usize).max(1);
    let shown = rows.len().min(max_rows);
    let row_h = (available / shown as f32).min(FANS_ROW_H * text * 1.6);
    for (i, row) in rows.iter().take(shown).enumerate() {
        let rect = Rect::from_min_size(pos2(area.left(), top + row_h * i as f32), vec2(area.width(), row_h));
        let angle = values.fan_angles.get(i).copied().unwrap_or(0.0);
        paint_fan_row(pc, rect, row, angle, scale, text);
    }
}

fn paint_fan_row(pc: &PaintContext<'_>, rect: Rect, row: &FanRow, angle: f32, scale: f32, text: f32) {
    let op = pc.opacity;
    let spinning = rotor_speed(row.rpm, row.duty_pct) > 0.0;
    let color = if spinning { fan_row_color(row.kind) } else { TEXT_MUTED };
    let rotor_r = (rect.height() * 0.42).min(11.0 * text);
    let center = pos2(rect.left() + rotor_r, rect.center().y);
    paint_rotor(pc.painter, center, rotor_r, angle, alpha(color, op), row.kind == FanRowKind::Pump);

    let text_left = center.x + rotor_r + 6.0 * scale;
    let value = match row.rpm {
        Some(rpm) => format!("{rpm:.0}"),
        None => "—".to_owned(),
    };
    let value_rect = pc.painter.text(
        pos2(rect.right() - 26.0 * text, rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        FontId::proportional(11.0 * text),
        alpha(if spinning { TEXT_PRIMARY } else { TEXT_MUTED }, op),
    );
    pc.painter.text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        "RPM",
        FontId::proportional(8.0 * text),
        alpha(TEXT_MUTED, op),
    );
    let mut name_right = value_rect.left() - 6.0 * scale;
    if let Some(duty) = row.duty_pct {
        let duty_rect = pc.painter.text(
            pos2(name_right, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{duty:.0}%"),
            FontId::proportional(9.0 * text),
            alpha(TEXT_MUTED, op),
        );
        name_right = duty_rect.left() - 6.0 * scale;
    }
    let name_painter = pc.painter.with_clip_rect(Rect::from_min_max(
        pos2(text_left, rect.top()),
        pos2(name_right.max(text_left), rect.bottom()),
    ));
    let has_bar = rect.height() >= 15.0 * text;
    let name_y = if has_bar { rect.center().y - 2.5 * scale } else { rect.center().y };
    name_painter.text(
        pos2(text_left, name_y),
        Align2::LEFT_CENTER,
        &row.name,
        FontId::proportional(9.5 * text),
        alpha(TEXT_PRIMARY, op),
    );
    // Cienki pasek obrotow pod nazwa (gdy wiersz jest dosc wysoki).
    if has_bar && name_right - text_left > 12.0 {
        let fraction = row.rpm.map(|rpm| (rpm / fan_row_max_rpm(row.kind)).clamp(0.0, 1.0)).unwrap_or(0.0);
        let bar = Rect::from_min_max(
            pos2(text_left, rect.center().y + 5.0 * text),
            pos2(name_right, rect.center().y + 7.5 * text),
        );
        paint_progress(pc.painter, bar, fraction, alpha(color, op), op);
    }
}

/// Wirnik: obrecz, piec wygietych lopatek i piasta; `angle` w radianach.
/// Pompa ma lopatki prostsze i grubsza piaste - odroznia sie od wentylatora.
fn paint_rotor(painter: &Painter, center: Pos2, radius: f32, angle: f32, color: Color32, pump: bool) {
    let polar = |r: f32, a: f32| center + vec2(a.cos(), a.sin()) * r;
    painter.circle_stroke(center, radius, Stroke::new((radius * 0.09).max(0.8), color.gamma_multiply(0.55)));
    const BLADES: usize = 5;
    let hub = radius * if pump { 0.38 } else { 0.26 };
    let tip = radius * 0.86;
    let sweep = if pump { 0.35 } else { 0.62 };
    for i in 0..BLADES {
        let a = angle + i as f32 * std::f32::consts::TAU / BLADES as f32;
        // Lopatka jako wypukly czworokat wygiety w kierunku obrotu.
        let points = vec![
            polar(hub, a - 0.12),
            polar(tip * 0.8, a + sweep * 0.35),
            polar(tip, a + sweep),
            polar(hub, a + 0.42),
        ];
        painter.add(eframe::egui::Shape::convex_polygon(points, color.gamma_multiply(0.85), Stroke::NONE));
    }
    painter.circle_filled(center, hub, color);
}


/// Naglowek: ikona + tytul, pod tytulem duza wartosc z jednostka, z prawej druga wartosc.
/// Zwraca dolna krawedz naglowka.
fn paint_header(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    show_extras: bool,
) -> f32 {
    let op = pc.opacity;
    let title_size = 11.0 * scale;
    let value_size = 20.0 * scale;
    let header_h = if widget.show_title { title_size + value_size + 2.0 * scale } else { value_size };

    let mut text_left = area.left();
    if widget.icon != WidgetIcon::None {
        let icon_size = (header_h * 0.78).min(26.0 * scale);
        let icon_rect = Rect::from_min_size(
            pos2(area.left(), area.top() + (header_h - icon_size) * 0.5),
            Vec2::splat(icon_size),
        );
        paint_icon(pc.painter, icon_rect, widget.icon, alpha(accent_color(widget), op));
        text_left = icon_rect.right() + 7.0 * scale;
    }

    let mut y = area.top();
    if widget.show_title {
        pc.painter.text(
            pos2(text_left, y),
            Align2::LEFT_TOP,
            widget.display_title(),
            FontId::proportional(title_size),
            alpha(TEXT_PRIMARY, op),
        );
        y += title_size + 2.0 * scale;
    }

    let color = values
        .primary
        .map(|v| value_color(widget, v))
        .unwrap_or(TEXT_MUTED);
    let value_text = format_value(widget.metric, values.primary);
    let value_rect = pc.painter.text(
        pos2(text_left, y),
        Align2::LEFT_TOP,
        &value_text,
        FontId::proportional(value_size),
        alpha(color, op),
    );
    let mut value_right = value_rect.right();
    if values.primary.is_some() {
        let unit_rect = pc.painter.text(
            pos2(value_rect.right() + 1.0, value_rect.bottom() - 2.0 * scale),
            Align2::LEFT_BOTTOM,
            display_unit(widget.metric, values.primary),
            FontId::proportional(value_size * 0.6),
            alpha(color, op),
        );
        value_right = unit_rect.right();
    }

    if show_extras && widget.value_grid_rows() == 0 {
        let column = Rect::from_min_max(pos2(area.center().x, area.top()), pos2(area.right(), area.top() + header_h));
        let min_left = value_right + 6.0 * scale;
        paint_extras_column(pc, column, &value_extras(widget, values), value_rect.center().y, scale, min_left);
    }

    area.top() + header_h
}

fn footer_height(widget: &WidgetConfig, scale: f32) -> f32 {
    match widget.footer {
        WidgetFooter::None => 0.0,
        _ => 12.0 * scale,
    }
}

fn paint_graph_card(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    text: f32,
) {
    let mut top = paint_header(pc, area, widget, values, text, true);
    let footer_h = footer_height(widget, text);
    let gap = 6.0 * scale;

    // Siatka wartosci pod naglowkiem, gdy dodatkow jest wiecej niz miesci kolumna w naglowku.
    let grid_rows = widget.value_grid_rows();
    if grid_rows > 0 {
        let grid = Rect::from_min_size(
            pos2(area.left(), top + 3.0 * scale),
            vec2(area.width(), config::VALUE_ROW_HEIGHT * text * grid_rows as f32),
        );
        paint_value_grid(pc, grid, &value_extras(widget, values), text);
        top = grid.bottom();
    }

    // Osobne wykresy dodatkowych metryk ukladane od dolu, glowny wykres dostaje reszte miejsca.
    let separate: Vec<(Metric, Option<f32>)> = values
        .extras
        .iter()
        .zip(&widget.extra)
        .filter(|(_, extra)| extra.chart == ExtraChart::Separate)
        .map(|(value, _)| *value)
        .collect();
    let row_h = SEPARATE_CHART_HEIGHT * scale + config::SEPARATE_CHART_STRIP * (text - scale);
    let mut bottom = area.bottom() - if footer_h > 0.0 { footer_h + gap } else { 0.0 };
    for (metric, value) in separate.iter().rev() {
        let chart_top = bottom - (row_h - gap);
        if chart_top - gap < top + 14.0 * scale {
            break;
        }
        let rect = Rect::from_min_max(pos2(area.left(), chart_top), pos2(area.right(), bottom));
        paint_separate_chart(pc, rect, *metric, *value, scale, text);
        bottom = chart_top - gap;
    }

    let plot = Rect::from_min_max(pos2(area.left(), top + gap), pos2(area.right(), bottom));
    if plot.height() > 6.0 {
        paint_history_plot(pc, plot, widget, scale, true);
        // FPS mierzony jest tylko w grach (okno na caly monitor) - bez gry mowimy to wprost,
        // zamiast zostawiac pusty wykres.
        if widget.metric.device() == Device::Game && pc.data.fps_process.is_none() {
            pc.painter.text(
                plot.center(),
                Align2::CENTER_CENTER,
                tr("Brak gry na pełnym ekranie", "No fullscreen game"),
                FontId::proportional(11.0 * text),
                alpha(TEXT_MUTED, pc.opacity),
            );
        }
    }
    if footer_h > 0.0 {
        let footer = Rect::from_min_max(pos2(area.left(), area.bottom() - footer_h), area.max);
        paint_footer(pc, footer, widget, values, text);
    }
}

fn paint_number_card(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    text: f32,
) {
    let op = pc.opacity;
    let color = values.primary.map(|v| value_color(widget, v)).unwrap_or(TEXT_MUTED);
    let mut top = area.top();
    if widget.show_title {
        let title_size = 13.0 * text;
        pc.painter.text(
            area.left_top(),
            Align2::LEFT_TOP,
            widget.display_title(),
            FontId::proportional(title_size),
            alpha(accent_color(widget), op),
        );
        top += title_size + 2.0 * scale;
    }
    let footer_h = footer_height(widget, text);
    let bottom = area.bottom() - if footer_h > 0.0 { footer_h + 3.0 * scale } else { 0.0 };
    let value_area = Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), bottom));
    let mut value_size = (value_area.height() * 0.95).clamp(10.0, 120.0);
    if widget.metric.is_state() {
        // Slowo jest dluzsze niz liczba - zmniejszamy je do szerokosci karty (~0.6 czcionki na litere).
        let letters = format_value(widget.metric, values.primary).chars().count().max(1) as f32;
        value_size = value_size.min(value_area.width() / (letters * 0.6));
    }
    let value_rect = pc.painter.text(
        value_area.left_center(),
        Align2::LEFT_CENTER,
        format_value(widget.metric, values.primary),
        FontId::proportional(value_size),
        alpha(color, op),
    );
    if values.primary.is_some() {
        pc.painter.text(
            pos2(value_rect.right() + 2.0, value_rect.bottom() - value_size * 0.12),
            Align2::LEFT_BOTTOM,
            display_unit(widget.metric, values.primary),
            FontId::proportional(value_size * 0.4),
            alpha(color, op),
        );
    }
    // Dodatki w wierszu tytulu, nad duza liczba - nie koliduja z nia.
    let column = Rect::from_min_max(pos2(area.center().x, area.top()), pos2(area.right(), bottom));
    paint_extras_column(pc, column, &value_extras(widget, values), area.top() + 7.0 * text, text, f32::NEG_INFINITY);
    if footer_h > 0.0 {
        let footer = Rect::from_min_max(pos2(area.left(), area.bottom() - footer_h), area.max);
        paint_footer(pc, footer, widget, values, text);
    }
}

fn paint_gauge_card(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    text: f32,
) {
    let op = pc.opacity;
    let mut top = area.top();
    if widget.show_title {
        pc.painter.text(
            pos2(area.center().x, top),
            Align2::CENTER_TOP,
            widget.display_title(),
            FontId::proportional(11.0 * text),
            alpha(TEXT_PRIMARY, op),
        );
        top += 13.0 * text;
    }
    let footer_h = footer_height(widget, text);
    let bottom = area.bottom() - if footer_h > 0.0 { footer_h + 3.0 * scale } else { 0.0 };
    let gauge_area = Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), bottom));
    let thickness = 7.0 * scale;
    let radius = (gauge_area.width().min(gauge_area.height()) * 0.5 - thickness * 0.5).max(4.0);
    let center = gauge_area.center();

    // Luk 270 stopni z przerwa na dole.
    let start = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    paint_arc(pc.painter, center, radius, start, sweep, thickness, alpha(PLOT_FILL, op * 0.9));
    if let Some(v) = values.primary {
        let t = widget.metric.normalize(v);
        if t > 0.0 {
            paint_arc(pc.painter, center, radius, start, sweep * t, thickness, alpha(value_color(widget, v), op));
        }
    }
    let ring_thickness = thickness * 0.55;
    let mut ring_radius = radius - thickness * 0.5 - ring_thickness * 0.5 - 2.5 * scale;
    for (metric, value) in &values.extras {
        if ring_radius < radius * 0.45 {
            break;
        }
        paint_arc(pc.painter, center, ring_radius, start, sweep, ring_thickness, alpha(PLOT_FILL, op * 0.9));
        if let Some(v) = value {
            let t = metric.normalize(*v);
            if t > 0.0 {
                paint_arc(pc.painter, center, ring_radius, start, sweep * t, ring_thickness, alpha(metric_color(*metric), op));
            }
        }
        ring_radius -= ring_thickness + 2.5 * scale;
    }
    let inner_radius = (ring_radius + ring_thickness).min(radius);
    let color = values.primary.map(|v| value_color(widget, v)).unwrap_or(TEXT_MUTED);
    let value_size = inner_radius * 0.62;
    pc.painter.text(
        center,
        Align2::CENTER_CENTER,
        format!(
            "{}{}",
            format_value(widget.metric, values.primary),
            if values.primary.is_some() { display_unit(widget.metric, values.primary) } else { "" }
        ),
        FontId::proportional(value_size),
        alpha(color, op),
    );
    if !values.extras.is_empty() {
        let text = values
            .extras
            .iter()
            .map(|(metric, value)| extra_text(*metric, *value))
            .collect::<Vec<_>>()
            .join("  ·  ");
        pc.painter.text(
            pos2(center.x, center.y + value_size * 0.85),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(value_size * 0.4),
            alpha(TEXT_MUTED, op),
        );
    }
    if footer_h > 0.0 {
        let footer = Rect::from_min_max(pos2(area.left(), area.bottom() - footer_h), area.max);
        paint_footer(pc, footer, widget, values, text);
    }
}

fn paint_bar_card(
    pc: &PaintContext<'_>,
    area: Rect,
    widget: &WidgetConfig,
    values: &WidgetValues,
    scale: f32,
    text: f32,
) {
    // Dodatkowe metryki sa tu wierszami z paskami pod glownym - w naglowku bylyby zdublowane.
    let header_bottom = paint_header(pc, area, widget, values, text, false);
    let footer_h = footer_height(widget, text);
    let bar_h = 8.0 * scale;
    let bar_top = (header_bottom + 5.0 * scale).min(area.bottom() - bar_h - footer_h);
    let bar = Rect::from_min_size(pos2(area.left(), bar_top), vec2(area.width(), bar_h));
    let fraction = values.primary.map(|v| widget.metric.normalize(v)).unwrap_or(0.0);
    let color = values.primary.map(|v| value_color(widget, v)).unwrap_or(TEXT_MUTED);
    paint_progress(pc.painter, bar, fraction, alpha(color, pc.opacity), pc.opacity);

    // Musi sie zgadzac z config::BAR_EXTRA_ROW_HEIGHT (o tyle rosnie karta na kazdy wiersz).
    let row_h = 13.0 * text;
    let mut y = bar.bottom() + 4.0 * scale;
    let limit = area.bottom() - if footer_h > 0.0 { footer_h + 3.0 * scale } else { 0.0 };
    for (metric, value) in &values.extras {
        if y + row_h > limit {
            break;
        }
        let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), row_h));
        let font = FontId::proportional(9.0 * text);
        let label = pc.painter.text(
            row.left_center(),
            Align2::LEFT_CENTER,
            metric.short_label(),
            font.clone(),
            alpha(TEXT_MUTED, pc.opacity),
        );
        let text = pc.painter.text(
            row.right_center(),
            Align2::RIGHT_CENTER,
            extra_text(*metric, *value),
            font,
            alpha(extra_color(*metric, *value), pc.opacity),
        );
        let small = Rect::from_min_max(
            pos2(row.left() + (label.width() + 6.0 * scale).max(row.width() * 0.28), row.center().y - 2.5 * scale),
            pos2(text.left() - 6.0 * scale, row.center().y + 2.5 * scale),
        );
        if small.width() > 4.0 {
            let fraction = value.map(|v| metric.normalize(v)).unwrap_or(0.0);
            paint_progress(pc.painter, small, fraction, alpha(metric_color(*metric), pc.opacity), pc.opacity);
        }
        y += row_h;
    }
    if footer_h > 0.0 {
        let footer = Rect::from_min_max(pos2(area.left(), area.bottom() - footer_h), area.max);
        paint_footer(pc, footer, widget, values, text);
    }
}

fn paint_footer(pc: &PaintContext<'_>, rect: Rect, widget: &WidgetConfig, values: &WidgetValues, scale: f32) {
    let op = pc.opacity;
    let font = FontId::proportional(9.5 * scale);
    match widget.footer {
        WidgetFooter::None => {}
        WidgetFooter::Stats => {
            let Some((min, avg, max)) = pc.data.stats(widget.metric) else {
                return;
            };
            let parts = [("Min", min), (tr("Śr.", "Avg"), avg), ("Max", max)];
            let slot = rect.width() / parts.len() as f32;
            for (i, (label, value)) in parts.into_iter().enumerate() {
                let x = rect.left() + slot * i as f32;
                let label_rect = pc.painter.text(
                    pos2(x, rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    font.clone(),
                    alpha(TEXT_MUTED, op),
                );
                pc.painter.text(
                    pos2(label_rect.right() + 3.0 * scale, rect.center().y),
                    Align2::LEFT_CENTER,
                    widget.metric.display_text(value),
                    font.clone(),
                    alpha(value_color(widget, value), op),
                );
            }
        }
        WidgetFooter::VramBar => {
            let label_rect = pc.painter.text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                "VRAM",
                font.clone(),
                alpha(TEXT_MUTED, op),
            );
            let detail = match (pc.data.vram_used_mb, pc.data.vram_total_mb) {
                (Some(used), Some(total)) => format!("{:.1} / {:.0} GB", used / 1024.0, total / 1024.0),
                _ => "—".to_owned(),
            };
            let detail_rect = pc.painter.text(
                rect.right_center(),
                Align2::RIGHT_CENTER,
                detail,
                font,
                alpha(TEXT_PRIMARY, op),
            );
            let bar = Rect::from_min_max(
                pos2(label_rect.right() + 6.0 * scale, rect.center().y - 3.0 * scale),
                pos2(detail_rect.left() - 6.0 * scale, rect.center().y + 3.0 * scale),
            );
            if bar.width() > 4.0 {
                let pct = pc.data.value(Metric::VramUsage);
                let fraction = pct.map(|p| p / 100.0).unwrap_or(0.0);
                let color = pct.map(|p| vram_color(widget, p)).unwrap_or(TEXT_MUTED);
                paint_progress(pc.painter, bar, fraction, alpha(color, op), op);
            }
        }
        WidgetFooter::Segments => {
            let label_rect = pc.painter.text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                widget.metric.short_label(),
                font,
                alpha(TEXT_MUTED, op),
            );
            let fraction = values.primary.map(|v| widget.metric.normalize(v)).unwrap_or(0.0);
            let color = values.primary.map(|v| value_color(widget, v)).unwrap_or(TEXT_MUTED);
            let area = Rect::from_min_max(
                pos2(label_rect.right() + 6.0 * scale, rect.center().y - 3.5 * scale),
                pos2(rect.right(), rect.center().y + 3.5 * scale),
            );
            const SEGMENTS: usize = 12;
            let gap = 2.0 * scale;
            let seg_w = (area.width() - gap * (SEGMENTS - 1) as f32) / SEGMENTS as f32;
            if seg_w > 1.0 {
                let lit = (fraction * SEGMENTS as f32).round() as usize;
                for i in 0..SEGMENTS {
                    let x = area.left() + i as f32 * (seg_w + gap);
                    let seg = Rect::from_min_size(pos2(x, area.top()), vec2(seg_w, area.height()));
                    let fill = if i < lit { alpha(color, op) } else { alpha(PLOT_FILL, op) };
                    pc.painter.rect_filled(seg, CornerRadius::same(1), fill);
                }
            }
        }
    }
}

/// Pasek VRAM uzywa progow metryki VRAM, a nie metryki glownej karty.
fn vram_color(widget: &WidgetConfig, pct: f32) -> Color32 {
    let (warn, crit) = Metric::VramUsage.default_thresholds();
    if pct >= crit {
        CRIT_COLOR
    } else if pct >= warn {
        WARN_COLOR
    } else {
        accent_color(widget)
    }
}

fn paint_progress(painter: &Painter, rect: Rect, fraction: f32, color: Color32, opacity: f32) {
    let radius = CornerRadius::same((rect.height() * 0.5).min(255.0) as u8);
    painter.rect_filled(rect, radius, alpha(PLOT_FILL, opacity));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let filled = Rect::from_min_size(rect.min, vec2((rect.width() * fraction).max(rect.height()), rect.height()));
        painter.rect_filled(filled, radius, color);
    }
}

/// Wykres historii: ciemne tlo, delikatna siatka, gradientowe wypelnienie pod krzywa i linia z poswiata.
fn paint_history_plot(pc: &PaintContext<'_>, plot: Rect, widget: &WidgetConfig, scale: f32, with_background: bool) {
    let op = pc.opacity;
    let painter = pc.painter.with_clip_rect(plot);
    if with_background {
        painter.rect_filled(plot, CornerRadius::same((3.0 * scale) as u8), alpha(PLOT_FILL, op * 0.85));
        for i in 1..4 {
            let y = plot.top() + plot.height() * i as f32 / 4.0;
            painter.hline(plot.x_range(), y, Stroke::new(1.0, alpha(CARD_BORDER, op * 0.18)));
        }
    }
    // Dodatkowe metryki w trybie "na wykresie glownym" jako cienkie linie (kazda w skali swojej
    // metryki), glowna na wierzchu z wypelnieniem i poswiata.
    for extra in widget.extra.iter().filter(|e| e.chart == ExtraChart::Line) {
        let color = metric_color(extra.metric);
        for segment in history_segments(pc, plot, extra.metric) {
            painter.line(segment, Stroke::new(1.1 * scale, alpha(color, op * 0.85)));
        }
    }
    let accent = accent_color(widget);
    for segment in history_segments(pc, plot, widget.metric) {
        paint_area(&painter, plot, &segment, accent, op);
        painter.line(segment.clone(), Stroke::new(3.5 * scale, alpha(accent, op * 0.18)));
        painter.line(segment, Stroke::new(1.4 * scale, alpha(accent, op)));
    }
}

/// Osobny wykres dodatkowej metryki: u gory pasek z etykieta i wartoscia, pod nim wykres
/// we wlasnej skali - napisy nie nachodza na krzywa.
fn paint_separate_chart(pc: &PaintContext<'_>, rect: Rect, metric: Metric, value: Option<f32>, scale: f32, text: f32) {
    let op = pc.opacity;
    let strip_h = config::SEPARATE_CHART_STRIP * text;
    let strip_y = rect.top() + strip_h * 0.5;
    let color = metric_color(metric);
    pc.painter.circle_filled(pos2(rect.left() + 2.6 * text, strip_y), 2.6 * text, alpha(color, op));
    pc.painter.text(
        pos2(rect.left() + 8.0 * text, strip_y),
        Align2::LEFT_CENTER,
        metric.short_label(),
        FontId::proportional(9.0 * text),
        alpha(TEXT_MUTED, op),
    );
    pc.painter.text(
        pos2(rect.right(), strip_y),
        Align2::RIGHT_CENTER,
        extra_text(metric, value),
        FontId::proportional(10.5 * text),
        alpha(extra_color(metric, value), op),
    );

    let chart = Rect::from_min_max(pos2(rect.left(), rect.top() + strip_h + 2.0 * scale), rect.max);
    if chart.height() < 4.0 {
        return;
    }
    let painter = pc.painter.with_clip_rect(chart);
    painter.rect_filled(chart, CornerRadius::same((3.0 * scale) as u8), alpha(PLOT_FILL, op * 0.85));
    painter.hline(chart.x_range(), chart.center().y, Stroke::new(1.0, alpha(CARD_BORDER, op * 0.18)));
    for segment in history_segments(pc, chart.shrink2(vec2(0.0, 1.5 * scale)), metric) {
        paint_area(&painter, chart, &segment, color, op * 0.8);
        painter.line(segment, Stroke::new(1.3 * scale, alpha(color, op)));
    }
}

/// Ciagle fragmenty historii metryki jako punkty wykresu (NaN = brak odczytu przerywa krzywa).
/// Os X ma stala dlugosc historii, a nowe probki wjezdzaja od prawej - inaczej po starcie
/// kilka probek rozciagaloby sie na cala szerokosc.
fn history_segments(pc: &PaintContext<'_>, plot: Rect, metric: Metric) -> Vec<Vec<Pos2>> {
    let (history, fixed_capacity) = pc.data.series(metric);
    let capacity = fixed_capacity.unwrap_or(pc.history_len).max(history.len()).max(2);
    let offset = capacity - history.len();
    let step = plot.width() / (capacity - 1) as f32;
    let mut segments = Vec::new();
    let mut current = Vec::new();
    for (i, &v) in history.iter().enumerate() {
        if v.is_finite() {
            let t = metric.normalize(v);
            current.push(pos2(
                plot.left() + step * (offset + i) as f32,
                plot.bottom() - t * (plot.height() - 2.0) - 1.0,
            ));
        } else if !current.is_empty() {
            segments.push(std::mem::take(&mut current));
        }
    }
    segments.push(current);
    segments.retain(|s| s.len() >= 2);
    segments
}

/// Kolor dodatkowej metryki na wykresach/paskach - jej domyslny akcent.
pub fn metric_color(metric: Metric) -> Color32 {
    let [r, g, b] = crate::config::default_accent(metric);
    Color32::from_rgb(r, g, b)
}

fn paint_area(painter: &Painter, plot: Rect, points: &[Pos2], color: Color32, opacity: f32) {
    let mut mesh = Mesh::default();
    let top_alpha = 0.45 * opacity;
    for &p in points {
        // Im wyzej punkt, tym mocniejszy kolor - gradient pionowy niezalezny od wartosci.
        let t = ((plot.bottom() - p.y) / plot.height()).clamp(0.0, 1.0);
        mesh.colored_vertex(p, alpha(color, top_alpha * (0.35 + 0.65 * t)));
        mesh.colored_vertex(pos2(p.x, plot.bottom()), alpha(color, 0.02 * opacity));
    }
    for i in 0..(points.len() as u32 - 1) {
        let (a, b, c, d) = (i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 3);
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    painter.add(mesh);
}

fn paint_arc(painter: &Painter, center: Pos2, radius: f32, start: f32, sweep: f32, thickness: f32, color: Color32) {
    let steps = ((sweep.abs() * radius / 3.0).ceil() as usize).clamp(8, 160);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * i as f32 / steps as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    // Zaokraglone konce luku.
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        painter.circle_filled(*first, thickness * 0.5, color);
        painter.circle_filled(*last, thickness * 0.5, color);
    }
    painter.line(points, Stroke::new(thickness, color));
}

/// Ikona Phosphor wysrodkowana w kwadracie `rect`.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: WidgetIcon, color: Color32) {
    if let Some(glyph) = crate::icons::glyph(icon) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(rect.height(), crate::icons::icon_family()),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_color_respects_thresholds() {
        let widget = WidgetConfig::new(1, Metric::GpuTemp, WidgetKind::Graph, [0.0, 0.0]);
        assert_eq!(value_color(&widget, 20.0), accent_color(&widget));
        assert_eq!(value_color(&widget, widget.crit_threshold + 1.0), CRIT_COLOR);
    }

    #[test]
    fn strip_fit_width_grows_with_content_and_font() {
        let ctx = eframe::egui::Context::default();
        let data = SensorData::default();
        let measure = |widget: &WidgetConfig| {
            let mut width = 0.0;
            let mut output = ctx.run_pass(Default::default(), |ctx| {
                let painter = ctx.layer_painter(eframe::egui::LayerId::background());
                let values = WidgetValues {
                    primary: None,
                    extras: widget.extra.iter().map(|e| (e.metric, None)).collect(),
                    fan_angles: Vec::new(),
                };
                width = strip_fit_width(&painter, &data, widget, &values);
            });
            // Bez renderera nikt nie wgrywa tekstur fontu - zmiany trzeba jawnie porzucic.
            output.textures_delta.clear();
            width
        };
        let mut widget = WidgetConfig::new(1, Metric::GpuLoad, WidgetKind::Strip, [0.0, 0.0]);
        let base = measure(&widget);
        assert!(base > 0.0);
        widget.add_extra(Metric::GpuTemp, ExtraChart::Value);
        widget.add_extra(Metric::RamUsed, ExtraChart::Value);
        let with_extras = measure(&widget);
        assert!(with_extras > base);
        widget.strip.sparkline = true;
        assert!(measure(&widget) > with_extras);
        widget.set_strip_font(32.0);
        assert!(measure(&widget) > with_extras * 1.5);
    }

    /// Kazda metryka na kazdej karcie, takze z wartosciami, ktorych czujnik nie powinien podac.
    #[test]
    fn every_card_survives_extreme_readings() {
        let ctx = eframe::egui::Context::default();
        crate::icons::install(&ctx);
        let odd = [None, Some(0.0), Some(-1.0), Some(65.0), Some(1e30), Some(f32::NAN), Some(f32::INFINITY), Some(f32::NEG_INFINITY)];
        for (step, value) in odd.into_iter().enumerate() {
            let mut data = SensorData { current: [value; Metric::ALL.len()], ..Default::default() };
            for (i, history) in data.history.iter_mut().enumerate() {
                history.extend((0..i * step).map(|n| if n % 3 == 0 { f32::NAN } else { value.unwrap_or(n as f32) }));
            }
            data.frame_times.extend([0.0, f32::NAN, 1e30, 16.6]);
            data.fans.fans.push(crate::sensors::fans::FanReading {
                id: "f".to_owned(),
                name: "Żółty".to_owned(),
                kind: crate::sensors::fans::FanKind::Board,
                rpm: value,
                duty_pct: value,
            });
            let mut output = ctx.run_pass(Default::default(), |ctx| {
                let painter = ctx.layer_painter(eframe::egui::LayerId::background());
                for metric in Metric::ALL {
                    for kind in WidgetKind::for_metric(metric) {
                        let mut widget = crate::config::suggested_widget(1, metric, kind, [0.0, 0.0]);
                        for (extra, chart) in widget.available_extra().into_iter().zip([ExtraChart::Line, ExtraChart::Separate, ExtraChart::Value].into_iter().cycle()) {
                            widget.add_extra(extra, chart);
                        }
                        for size in [Vec2::from(kind.min_size()), Vec2::from(widget.size) * 1.5] {
                            widget.size = size.into();
                            for zoom in [0.3, 1.0] {
                                let values = WidgetValues {
                                    primary: data.value(metric),
                                    extras: widget.extra.iter().map(|e| (e.metric, data.value(e.metric))).collect(),
                                    fan_angles: vec![0.0; fan_rows(&data, Some(&widget)).len()],
                                };
                                let pc = PaintContext { painter: &painter, data: &data, opacity: 1.0, history_len: 60, zoom };
                                paint_widget(&pc, Rect::from_min_size(pos2(0.0, 0.0), size * zoom), &widget, &values);
                            }
                        }
                    }
                }
            });
            let shapes = std::mem::take(&mut output.shapes);
            for primitive in ctx.tessellate(shapes, 1.0) {
                if let eframe::egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                    assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()), "wartosc {value:?}");
                }
            }
            output.textures_delta.clear();
        }
    }
}

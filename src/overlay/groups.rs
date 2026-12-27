//! Grupy kart przyklejone do krawedzi ekranu oraz skrocony podglad ekranu.
//!
//! - `arrange` wylicza `pos` kart z grup (rogi i srodki krawedzi); karty "dowolne" zostaja, gdzie sa.
//!   Kolejnosc w grupie = kolejnosc na liscie `Config::widgets`.
//! - `place_in_group`, `move_group`, `adopt_free` to operacje przeciagania i przyklejania.
//! - `ScreenMap` skraca puste pasy ekranu, zeby karty na podgladzie byly wieksze.
//!
//! Czysta logika bez UI. Zalozenie: `screen` zaczyna sie w (0, 0), a karty maja rozmiary w punktach.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::config::{Anchor, Config, GroupDirection, GroupStyle, WidgetConfig};

/// Jaka czesc wymiaru ekranu ma skrocony podglad (wiecej, gdy karty sie nie mieszcza).
const COMPACT_RATIO: f32 = 0.55;
/// Tyle punktow kazdego pustego pasa zostaje bez skracania - odstepy miedzy kartami wygladaja wtedy normalnie.
const KEPT_GAP: f32 = 24.0;

pub fn widget_rect(widget: &WidgetConfig) -> Rect {
    Rect::from_min_size(widget.pos.into(), widget.size.into())
}

/// Polozenie na osi: -1 = poczatek, 0 = srodek, 1 = koniec; `free` to wolne miejsce.
fn align(side: i8, free: f32) -> f32 {
    match side {
        -1 => 0.0,
        0 => free * 0.5,
        _ => free,
    }
}

/// Prostokaty kart jednej grupy. Kolumna albo rzad zawija sie, gdy braknie ekranu.
fn group_rects(anchor: Anchor, style: GroupStyle, margin: f32, sizes: &[Vec2], screen: Rect) -> Vec<Rect> {
    let (side_x, side_y) = anchor.sides();
    let vertical = style.direction == GroupDirection::Column;
    // Os glowna = kierunek ukladania kart w linii, poprzeczna = kolejne linie.
    let (main, cross) = if vertical { (1, 0) } else { (0, 1) };
    let area = screen.shrink(margin);
    let limit = area.size()[main];
    let per_line = if style.direction == GroupDirection::Grid { style.columns as usize } else { usize::MAX };

    struct Line {
        items: Vec<usize>,
        main: f32,
        cross: f32,
    }
    let mut lines: Vec<Line> = Vec::new();
    for (i, size) in sizes.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if line.items.len() < per_line && line.main + style.gap + size[main] <= limit => {
                line.items.push(i);
                line.main += style.gap + size[main];
                line.cross = line.cross.max(size[cross]);
            }
            _ => lines.push(Line { items: vec![i], main: size[main], cross: size[cross] }),
        }
    }
    // Przy prawej krawedzi pierwsza kolumna lezy najblizej brzegu.
    if vertical && side_x == 1 {
        lines.reverse();
    }

    let mut block = Vec2::ZERO;
    block[main] = lines.iter().map(|l| l.main).fold(0.0, f32::max);
    block[cross] = lines.iter().map(|l| l.cross).sum::<f32>() + style.gap * lines.len().saturating_sub(1) as f32;
    let free = (area.size() - block).max(Vec2::ZERO);
    let origin = area.min + vec2(align(side_x, free.x), align(side_y, free.y));
    let side = |axis: usize| if axis == 0 { side_x } else { side_y };

    let mut rects = vec![Rect::ZERO; sizes.len()];
    let mut across = 0.0;
    for line in &lines {
        let mut along = align(side(main), block[main] - line.main);
        for &i in &line.items {
            let mut offset = Vec2::ZERO;
            offset[main] = along;
            offset[cross] = across + align(side(cross), line.cross - sizes[i][cross]);
            // Pelne punkty - inaczej tekst wysrodkowanych grup bylby rozmyty.
            rects[i] = Rect::from_min_size((origin + offset).round(), sizes[i]);
            along += sizes[i][main] + style.gap;
        }
        across += line.cross + style.gap;
    }
    rects
}

/// Ustawia karty z grup na ich miejscach. Wywolywac po kazdej zmianie kart, grup albo rozmiaru ekranu.
pub fn arrange(config: &mut Config, screen: Rect) {
    for anchor in Anchor::EDGES {
        let members: Vec<usize> = (0..config.widgets.len()).filter(|i| config.widgets[*i].anchor == anchor).collect();
        if members.is_empty() {
            continue;
        }
        let sizes: Vec<Vec2> = members.iter().map(|i| config.widgets[*i].size.into()).collect();
        let rects = group_rects(anchor, config.group_style(anchor), config.group_margin, &sizes, screen);
        for (i, rect) in members.into_iter().zip(rects) {
            config.widgets[i].pos = rect.min.into();
        }
    }
}

/// Wstawia karte do grupy tam, gdzie srodek jej miejsca wypada najblizej `target`.
pub fn place_in_group(config: &mut Config, id: u64, anchor: Anchor, target: Pos2, screen: Rect) {
    let Some(index) = config.widgets.iter().position(|w| w.id == id) else { return };
    let mut widget = config.widgets.remove(index);
    widget.anchor = anchor;
    let members: Vec<usize> = (0..config.widgets.len()).filter(|i| config.widgets[*i].anchor == anchor).collect();
    let sizes: Vec<Vec2> = members.iter().map(|i| config.widgets[*i].size.into()).collect();
    let style = config.group_style(anchor);
    let distance = |slot: usize| {
        let mut sizes = sizes.clone();
        sizes.insert(slot, widget.size.into());
        group_rects(anchor, style, config.group_margin, &sizes, screen)[slot].center().distance(target)
    };
    let best = (0..=members.len()).min_by(|a, b| distance(*a).total_cmp(&distance(*b))).unwrap_or(0);
    let at = match (members.get(best), members.last()) {
        (Some(next), _) => *next,
        (None, Some(last)) => last + 1,
        (None, None) => index,
    };
    config.widgets.insert(at, widget);
}

/// Przenosi cala grupe; na zajetym miejscu jej karty dolaczaja na koniec tamtejszej grupy.
pub fn move_group(config: &mut Config, from: Anchor, to: Anchor) {
    if from == to || from == Anchor::Free || to == Anchor::Free {
        return;
    }
    if !config.widgets.iter().any(|w| w.anchor == to) {
        let style = config.group_style(from);
        config.set_group_style(to, style);
    }
    let (mut moving, mut rest): (Vec<_>, Vec<_>) = config.widgets.drain(..).partition(|w| w.anchor == from);
    for widget in &mut moving {
        widget.anchor = to;
    }
    rest.append(&mut moving);
    config.widgets = rest;
}

/// Zamienia sasiadow w grupie: karta `id` o jedno miejsce wczesniej albo dalej.
pub fn reorder(config: &mut Config, id: u64, forward: bool) -> bool {
    let Some(index) = config.widgets.iter().position(|w| w.id == id) else { return false };
    let anchor = config.widgets[index].anchor;
    let neighbour = |w: &WidgetConfig| w.anchor == anchor;
    let other = if forward {
        config.widgets[index + 1..].iter().position(neighbour).map(|i| index + 1 + i)
    } else {
        config.widgets[..index].iter().rposition(neighbour)
    };
    let Some(other) = other else { return false };
    config.widgets.swap(index, other);
    true
}

/// Przykleja dowolnie ustawione karty do najblizszych krawedzi, zachowujac ich kolejnosc na ekranie.
/// Karty ze srodka ekranu i przypiete zostaja bez zmian.
pub fn adopt_free(config: &mut Config, screen: Rect) {
    for anchor in Anchor::EDGES {
        let (mut moving, rest): (Vec<_>, Vec<_>) = config
            .widgets
            .drain(..)
            .partition(|w| w.anchor == Anchor::Free && !w.pinned && Anchor::at(widget_rect(w).center(), screen) == anchor);
        config.widgets = rest;
        if moving.is_empty() {
            continue;
        }
        // Wiersze: karta nalezy do wiersza, gdy zaczyna sie nad srodkiem jego pierwszej karty.
        moving.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]));
        let mut rows: Vec<Vec<WidgetConfig>> = Vec::new();
        for widget in moving {
            match rows.last_mut() {
                Some(row) if widget.pos[1] < widget_rect(&row[0]).center().y => row.push(widget),
                _ => rows.push(vec![widget]),
            }
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
        if !config.widgets.iter().any(|w| w.anchor == anchor) {
            let direction = match (rows.len(), columns) {
                (_, 1) => GroupDirection::Column,
                (1, _) => GroupDirection::Row,
                _ => GroupDirection::Grid,
            };
            let columns = (columns as u32).clamp(GroupStyle::COLUMNS.0, GroupStyle::COLUMNS.1);
            config.set_group_style(anchor, GroupStyle { direction, columns, ..GroupStyle::default_for(anchor) });
        }
        for mut row in rows {
            row.sort_by(|a, b| a.pos[0].total_cmp(&b.pos[0]));
            for mut widget in row {
                widget.anchor = anchor;
                config.widgets.push(widget);
            }
        }
    }
}

/// Czy karta z grupy nachodzi na inna. Dwie karty dowolne moga lezec na sobie celowo.
pub fn clashes(widgets: &[WidgetConfig], index: usize) -> bool {
    let widget = &widgets[index];
    let rect = widget_rect(widget).shrink(1.0);
    widgets.iter().enumerate().any(|(i, other)| {
        i != index
            && (widget.anchor != Anchor::Free || other.anchor != Anchor::Free)
            && rect.intersects(widget_rect(other).shrink(1.0))
    })
}

/// Zajete odcinki jednej osi (posortowane, zlaczone, przyciete do `0..=len`).
fn occupied(spans: impl Iterator<Item = (f32, f32)>, len: f32) -> Vec<(f32, f32)> {
    let mut spans: Vec<(f32, f32)> =
        spans.map(|(a, b)| (a.clamp(0.0, len), b.clamp(0.0, len))).filter(|(a, b)| b > a).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for (start, end) in spans {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Puste pasy miedzy zajetymi odcinkami (i przy brzegach ekranu).
fn gaps(spans: &[(f32, f32)], len: f32) -> Vec<(f32, f32)> {
    let mut gaps = Vec::new();
    let mut at = 0.0;
    for &(start, end) in spans {
        if start > at {
            gaps.push((at, start));
        }
        at = end;
    }
    if len > at {
        gaps.push((at, len));
    }
    gaps
}

/// Odwzorowanie ekranu na podglad: karty zachowuja rozmiar, a puste pasy sa krotsze.
/// Proporcje ekranu zostaja takie same.
#[derive(Clone)]
pub struct ScreenMap {
    /// Punkty lamanej (ekran, podglad) dla osi X i Y.
    knots: [Vec<(f32, f32)>; 2],
    pub size: Vec2,
}

impl ScreenMap {
    pub fn new(rects: &[Rect], screen: Rect, compact: bool) -> Self {
        let full = screen.size();
        if !compact {
            return Self { knots: [vec![(0.0, 0.0), (full.x, full.x)], vec![(0.0, 0.0), (full.y, full.y)]], size: full };
        }
        let axes = [0, 1].map(|axis| {
            let gaps = gaps(&occupied(rects.iter().map(|r| (r.min[axis], r.max[axis])), full[axis]), full[axis]);
            let spare: f32 = gaps.iter().map(|(a, b)| (b - a - KEPT_GAP).max(0.0)).sum();
            (gaps, spare)
        });
        let ratio = [0, 1].map(|axis| (full[axis] - axes[axis].1) / full[axis]).into_iter().fold(COMPACT_RATIO, f32::max);
        let size = full * ratio;
        let knots = [0, 1].map(|axis| {
            let (gaps, spare) = &axes[axis];
            let kept = if *spare > 0.0 { (size[axis] - (full[axis] - spare)) / spare } else { 1.0 };
            let mut knots = vec![(0.0, 0.0)];
            let mut cut = 0.0;
            for &(start, end) in gaps {
                knots.push((start, start - cut));
                cut += (end - start - KEPT_GAP).max(0.0) * (1.0 - kept);
                knots.push((end, end - cut));
            }
            knots.push((full[axis], full[axis] - cut));
            knots
        });
        Self { knots, size }
    }

    fn axis(&self, axis: usize, value: f32) -> f32 {
        let knots = &self.knots[axis];
        for pair in knots.windows(2) {
            let ((a, va), (b, vb)) = (pair[0], pair[1]);
            if value <= b {
                return if b > a { va + (value - a) / (b - a) * (vb - va) } else { vb };
            }
        }
        knots.last().map_or(value, |last| last.1)
    }

    pub fn point(&self, p: Pos2) -> Pos2 {
        pos2(self.axis(0, p.x), self.axis(1, p.y))
    }

    /// Karta na podgladzie: ten sam rozmiar, przeliczony srodek.
    pub fn rect(&self, rect: Rect) -> Rect {
        Rect::from_center_size(self.point(rect.center()), rect.size())
    }
}

/// Srodek dowolnie przesuwanej karty na ekranie, dla ktorego na podgladzie wypada ona w punkcie
/// `target` (ulamek podgladu 0..1). Polozenie karty samo zmienia skracanie pasow, wiec szukamy
/// go polowieniem zamiast odwracac odwzorowanie.
pub fn center_for_preview(target: Vec2, size: Vec2, others: &[Rect], screen: Rect, compact: bool) -> Pos2 {
    let full = screen.size();
    let mut center = pos2(target.x * full.x, target.y * full.y);
    if !compact {
        return center;
    }
    let mut rects = others.to_vec();
    rects.push(Rect::ZERO);
    let last = rects.len() - 1;
    // Osie wplywaja na siebie przez wspolna skale - drugi przebieg ja uzgadnia.
    for _ in 0..2 {
        for axis in 0..2 {
            let half = (size[axis] * 0.5).min(full[axis] * 0.5);
            let (mut low, mut high) = (half, full[axis] - half);
            for _ in 0..16 {
                center[axis] = (low + high) * 0.5;
                rects[last] = Rect::from_center_size(center, size);
                let map = ScreenMap::new(&rects, screen, true);
                if map.axis(axis, center[axis]) / map.size[axis] < target[axis] {
                    low = center[axis];
                } else {
                    high = center[axis];
                }
            }
        }
    }
    center
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WidgetKind;
    use crate::metrics::Metric;

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(2560.0, 1440.0))
    }

    fn card(id: u64, anchor: Anchor) -> WidgetConfig {
        let mut widget = WidgetConfig::new(id, Metric::CpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        widget.size = [200.0, 100.0];
        widget.anchor = anchor;
        widget
    }

    fn config(widgets: Vec<WidgetConfig>) -> Config {
        Config { widgets, groups: Vec::new(), group_margin: 16.0, ..Default::default() }
    }

    fn ids(config: &Config) -> Vec<u64> {
        config.widgets.iter().map(|w| w.id).collect()
    }

    #[test]
    fn column_sticks_to_its_corner() {
        let mut c = config(vec![card(1, Anchor::BottomRight), card(2, Anchor::BottomRight)]);
        arrange(&mut c, screen());
        assert_eq!(c.widgets[1].pos, [2560.0 - 216.0, 1440.0 - 116.0]);
        assert_eq!(c.widgets[0].pos, [2560.0 - 216.0, 1440.0 - 116.0 - 108.0]);
        // Inna rozdzielczosc - karty dalej przy rogu.
        arrange(&mut c, Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0)));
        assert_eq!(c.widgets[1].pos, [1920.0 - 216.0, 1080.0 - 116.0]);
    }

    #[test]
    fn game_templates_fit_on_a_small_screen() {
        let small = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        for game in crate::games::GAMES {
            let mut c = config(game.cards());
            arrange(&mut c, small);
            assert!(c.widgets.iter().all(|w| small.contains_rect(widget_rect(w))), "{}", game.key);
            assert!((0..c.widgets.len()).all(|i| !clashes(&c.widgets, i)), "{}", game.key);
        }
    }

    #[test]
    fn free_cards_are_not_moved() {
        let mut free = card(1, Anchor::Free);
        free.pos = [123.0, 456.0];
        let mut c = config(vec![free]);
        arrange(&mut c, screen());
        assert_eq!(c.widgets[0].pos, [123.0, 456.0]);
    }

    #[test]
    fn grid_and_overflowing_column_wrap() {
        let mut c = config((1..=3).map(|id| card(id, Anchor::TopLeft)).collect());
        c.set_group_style(Anchor::TopLeft, GroupStyle { direction: GroupDirection::Grid, gap: 8.0, columns: 2 });
        arrange(&mut c, screen());
        assert_eq!(c.widgets[1].pos, [224.0, 16.0]);
        assert_eq!(c.widgets[2].pos, [16.0, 124.0]);

        let mut c = config((1..=14).map(|id| card(id, Anchor::TopRight)).collect());
        arrange(&mut c, screen());
        assert!(c.widgets.iter().all(|w| screen().contains_rect(widget_rect(w))));
        assert!(c.widgets[13].pos[0] < c.widgets[0].pos[0]);
    }

    #[test]
    fn card_lands_in_nearest_slot() {
        let mut c = config(vec![card(1, Anchor::TopLeft), card(2, Anchor::TopLeft), card(3, Anchor::Free)]);
        place_in_group(&mut c, 3, Anchor::TopLeft, pos2(116.0, 170.0), screen());
        assert_eq!(ids(&c), [1, 3, 2]);
        place_in_group(&mut c, 3, Anchor::TopLeft, pos2(116.0, 900.0), screen());
        assert_eq!(ids(&c), [1, 2, 3]);
        place_in_group(&mut c, 3, Anchor::TopLeft, pos2(116.0, 0.0), screen());
        assert_eq!(ids(&c), [3, 1, 2]);
    }

    #[test]
    fn moved_group_keeps_style_or_joins_existing() {
        let mut c = config(vec![card(1, Anchor::TopLeft), card(2, Anchor::Right), card(3, Anchor::TopLeft)]);
        let style = GroupStyle { direction: GroupDirection::Row, gap: 20.0, columns: 3 };
        c.set_group_style(Anchor::TopLeft, style);
        move_group(&mut c, Anchor::TopLeft, Anchor::Bottom);
        assert_eq!(c.group_style(Anchor::Bottom), style);
        move_group(&mut c, Anchor::Bottom, Anchor::Right);
        assert_eq!(ids(&c), [2, 1, 3]);
        assert_eq!(c.group_style(Anchor::Right), GroupStyle::default_for(Anchor::Right));
    }

    #[test]
    fn reorder_skips_other_groups() {
        let mut c = config(vec![card(1, Anchor::TopLeft), card(2, Anchor::Right), card(3, Anchor::TopLeft)]);
        assert!(reorder(&mut c, 1, true));
        assert_eq!(ids(&c), [3, 2, 1]);
        assert!(!reorder(&mut c, 1, true));
    }

    #[test]
    fn adopting_free_cards_keeps_their_look() {
        let mut widgets: Vec<_> = (1..=5).map(|id| card(id, Anchor::Free)).collect();
        for (widget, pos) in widgets.iter_mut().zip([[224.0, 16.0], [16.0, 16.0], [16.0, 124.0], [224.0, 124.0], [1200.0, 700.0]]) {
            widget.pos = pos;
        }
        let mut c = config(widgets);
        let before: Vec<_> = c.widgets.iter().map(|w| (w.id, w.pos)).collect();
        adopt_free(&mut c, screen());
        arrange(&mut c, screen());
        assert_eq!(c.group_style(Anchor::TopLeft).direction, GroupDirection::Grid);
        for (id, pos) in before {
            assert_eq!(c.widgets.iter().find(|w| w.id == id).unwrap().pos, pos);
        }
        // Karta ze srodka ekranu zostaje dowolna.
        assert_eq!(c.widgets.iter().filter(|w| w.anchor == Anchor::Free).count(), 1);
    }

    #[test]
    fn compact_map_shortens_only_empty_space() {
        let rects = [
            Rect::from_min_size(pos2(16.0, 16.0), vec2(200.0, 100.0)),
            Rect::from_min_size(pos2(224.0, 16.0), vec2(200.0, 100.0)),
            Rect::from_min_size(pos2(2344.0, 1324.0), vec2(200.0, 100.0)),
        ];
        let map = ScreenMap::new(&rects, screen(), true);
        assert!((map.size.x - 2560.0 * COMPACT_RATIO).abs() < 0.1);
        let shown = rects.map(|r| map.rect(r));
        assert!((shown[0].min.x - 16.0).abs() < 0.01);
        assert!((shown[1].left() - shown[0].right() - 8.0).abs() < 0.01);
        assert!((map.size.x - shown[2].right() - 16.0).abs() < 0.1);
        assert!((map.size.y - shown[2].bottom() - 16.0).abs() < 0.1);
        // Ekran wypelniony kartami - nie ma czego skracac.
        let full = ScreenMap::new(&[screen()], screen(), true);
        assert_eq!(full.size, screen().size());
    }

    #[test]
    fn dragged_card_stays_under_pointer() {
        let others = [Rect::from_min_size(pos2(16.0, 16.0), vec2(200.0, 100.0)), Rect::from_min_size(pos2(1500.0, 900.0), vec2(300.0, 80.0))];
        let size = vec2(200.0, 100.0);
        for target in [vec2(0.5, 0.5), vec2(0.3, 0.7), vec2(0.62, 0.2)] {
            let center = center_for_preview(target, size, &others, screen(), true);
            let mut rects = others.to_vec();
            rects.push(Rect::from_center_size(center, size));
            let map = ScreenMap::new(&rects, screen(), true);
            let shown = map.point(center);
            assert!((shown.x / map.size.x - target.x).abs() < 0.01, "{target:?} {shown:?}");
            assert!((shown.y / map.size.y - target.y).abs() < 0.01, "{target:?} {shown:?}");
        }
    }

    #[test]
    fn clash_needs_a_grouped_card() {
        let free = vec![card(1, Anchor::Free), card(2, Anchor::Free)];
        assert!(!clashes(&free, 0));
        let mixed = vec![card(1, Anchor::TopLeft), card(2, Anchor::Free)];
        assert!(clashes(&mixed, 0) && clashes(&mixed, 1));
    }
}

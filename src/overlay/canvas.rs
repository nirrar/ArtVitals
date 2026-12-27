//! Podglad ekranu w oknie konfiguracji: rysunek monitora z kartami i przeciaganie.
//!
//! - monitor (ramka, podstawka, podpis z rozdzielczoscia, tapeta albo zrzut z gry) ma jasno mowic,
//!   ze to ekran uzytkownika; powiekszanie dziala wewnatrz ramki,
//! - `Geometry` przelicza punkty ekranu na piksele podgladu (przez `groups::ScreenMap`, ktory skraca
//!   puste miejsce),
//! - karta upuszczona w jednym z 8 pol przy krawedzi dolacza do tamtejszej grupy, a w srodkowym polu
//!   (albo z Alt) dostaje wlasna pozycje; Shift wylacza przyciaganie, Esc cofa przeciaganie.
//!
//! Przeciaganie prowadzi globalny stan myszy, a nie odpowiedz kontrolki - uchwyt grupy i kafelek nowej
//! karty zmieniaja w trakcie ruchu swoje identyfikatory.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

use super::app::{OverlayApp, WidgetAction, clamp_to_screen};
use super::groups::{self, ScreenMap, widget_rect};
use super::layout::{Guide, SnapSettings, snap_move, snap_resize};
use super::screenshot;
use super::ui_kit::{self, Palette};
use crate::config::{self, Anchor, CardLayout, WidgetKind};
use crate::i18n::tr;
use crate::metrics::Metric;
use crate::widgets;

const RESIZE_HANDLE: f32 = 14.0;
const GUIDE_COLOR: Color32 = Color32::from_rgb(0, 214, 255);
const CLASH_COLOR: Color32 = Color32::from_rgb(255, 196, 64);
const ZOOM_STEP: f32 = 1.25;
const ZOOM_RANGE: (f32, f32) = (1.0, 8.0);
/// Ramka monitora: boki, dol z podpisem i miejsce na podstawke.
const BEZEL: f32 = 12.0;
const CHIN: f32 = 30.0;
const STAND: f32 = 46.0;
const HINT_HEIGHT: f32 = 24.0;

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Move,
    Resize,
    Group(Anchor),
    /// Kafelek z panelu; karta powstaje dopiero nad ekranem.
    New(Metric),
}

pub(super) struct Drag {
    id: u64,
    mode: DragMode,
    /// Karta w chwili zlapania (punkty ekranu).
    start: Rect,
    /// Mysz w chwili zlapania i skala podgladu z tej chwili.
    press: Pos2,
    scale: f32,
    /// Odleglosc myszy od srodka karty (w punktach karty).
    grab: Vec2,
    before: CardLayout,
}

/// Powiekszenie podgladu i punkt (ulamek ekranu) w srodku ramki.
pub(super) struct PreviewView {
    zoom: f32,
    center: Vec2,
}

impl Default for PreviewView {
    fn default() -> Self {
        Self { zoom: 1.0, center: Vec2::splat(0.5) }
    }
}

impl PreviewView {
    /// Prostokat calego ekranu w pikselach; `frame` = widoczna szyba monitora.
    fn rect(&self, frame: Rect) -> Rect {
        let size = frame.size() * self.zoom;
        Rect::from_min_size(frame.center() - self.center * size, size)
    }

    /// Szyba nie moze pokazac niczego poza ekranem.
    fn clamp(&mut self) {
        self.zoom = self.zoom.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        let half = 0.5 / self.zoom;
        self.center = self.center.clamp(Vec2::splat(half), Vec2::splat(1.0 - half));
    }

    /// Punkt pod `anchor` zostaje na miejscu.
    fn zoom_about(&mut self, frame: Rect, anchor: Pos2, factor: f32) {
        let view = self.rect(frame);
        let point = (anchor - view.min) / view.size();
        self.zoom = (self.zoom * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        self.center = point - (anchor - frame.center()) / (frame.size() * self.zoom);
        self.clamp();
    }
}

struct Geometry {
    view: Rect,
    map: ScreenMap,
}

impl Geometry {
    fn scale(&self) -> f32 {
        self.view.width() / self.map.size.x
    }

    fn rect(&self, screen_rect: Rect) -> Rect {
        let shown = self.map.rect(screen_rect);
        let place = |p: Pos2| self.view.min + p.to_vec2() * self.scale();
        Rect::from_min_max(place(shown.min), place(shown.max))
    }

    fn point(&self, p: Pos2) -> Pos2 {
        self.view.min + self.map.point(p).to_vec2() * self.scale()
    }

    /// Punkt podgladu jako punkt ekranu liczony od strony, do ktorej przyklejona jest grupa -
    /// skrocone puste miejsce po drugiej stronie nie zmienia wtedy wyniku.
    fn edge_point(&self, p: Pos2, anchor: Anchor, screen: Rect) -> Pos2 {
        let shown = (p - self.view.min) / self.scale();
        let (x, y) = anchor.sides();
        let axis = |side: i8, value: f32, short: f32, full: f32| match side {
            -1 => value,
            0 => full * 0.5 + value - short * 0.5,
            _ => full - (short - value),
        };
        pos2(axis(x, shown.x, self.map.size.x, screen.width()), axis(y, shown.y, self.map.size.y, screen.height()))
    }
}

/// Najwiekszy monitor o proporcjach ekranu mieszczacy sie w `stage`; zwraca sama szybe.
fn monitor_glass(stage: Rect, screen: Rect) -> Rect {
    let room = (stage.size() - vec2(2.0 * BEZEL, BEZEL + CHIN + STAND)).max(Vec2::splat(50.0));
    let scale = (room.x / screen.width()).min(room.y / screen.height());
    let size = screen.size() * scale;
    let total = size.y + BEZEL + CHIN + STAND;
    let top = stage.center().y - total * 0.5 + BEZEL;
    Rect::from_min_size(pos2(stage.center().x - size.x * 0.5, top), size)
}

impl OverlayApp {
    fn geometry(&self, glass: Rect) -> Geometry {
        let rects: Vec<Rect> = self.config.widgets.iter().map(widget_rect).collect();
        Geometry { view: self.settings.view.rect(glass), map: ScreenMap::new(&rects, self.screen, self.config.preview_compact) }
    }

    pub(super) fn canvas_ui(&mut self, ui: &mut egui::Ui, pal: &Palette, actions: &mut Vec<WidgetAction>) {
        let mut zoom_command = None;
        ui.horizontal(|ui| {
            let (can_undo, can_redo) = (self.settings.history.can_undo(), self.settings.history.can_redo());
            let (undo, redo) = (crate::icons::UNDO.to_string(), crate::icons::REDO.to_string());
            match ui_kit::pill_buttons(ui, pal, &[(&undo, can_undo), (&redo, can_redo)]) {
                Some(0) => self.undo(),
                Some(_) => self.redo(),
                None => {}
            }
            let percent = format!("{:.0}%", self.settings.view.zoom * 100.0);
            zoom_command = ui_kit::pill_buttons(
                ui,
                pal,
                &[("−", self.settings.view.zoom > ZOOM_RANGE.0), (&percent, true), ("+", true), (tr("Dopasuj", "Fit"), true)],
            );
            if ui_kit::toggle(ui, pal, &mut self.config.preview_compact).changed() {
                self.mark_dirty();
            }
            ui.label(RichText::new(tr("Duże karty", "Large cards")).color(pal.label)).on_hover_text(tr(
                "Skraca puste miejsce na podglądzie, żeby karty były większe. Nie zmienia ich położenia w grze.",
                "Shortens empty space in the preview so cards look larger. Doesn't change their position in game.",
            ));
            self.background_menu(ui, pal);
        });
        ui.add_space(8.0);

        let available = ui.available_rect_before_wrap();
        let stage = Rect::from_min_max(available.min, pos2(available.max.x, available.max.y - HINT_HEIGHT));
        let glass = monitor_glass(stage, self.screen);
        self.settings.monitor_rect = Some(Rect::from_min_max(
            glass.min - Vec2::splat(BEZEL),
            pos2(glass.right() + BEZEL, glass.bottom() + CHIN + STAND),
        ));

        // Przyciski przyblizaja na zaznaczona karte albo grupe - srodek ekranu zwykle jest pusty.
        let geometry = self.geometry(glass);
        let focus = self
            .config
            .widgets
            .iter()
            .filter(|w| self.settings.selected == Some(w.id) || self.settings.selected_group == Some(w.anchor))
            .map(|w| geometry.rect(widget_rect(w)))
            .reduce(Rect::union)
            .map_or(glass.center(), |r| r.center());
        let interactive = self.settings.canvas_active();
        let view = &mut self.settings.view;
        match zoom_command {
            Some(0) => view.zoom_about(glass, focus, 1.0 / ZOOM_STEP),
            Some(2) => {
                view.center = (focus - geometry.view.min) / geometry.view.size();
                view.zoom *= ZOOM_STEP;
                view.clamp();
            }
            Some(_) => *view = PreviewView::default(),
            None => {}
        }
        if interactive && let Some(pointer) = ui.ctx().pointer_hover_pos().filter(|p| glass.contains(*p)) {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (scroll * 0.0015).exp();
            if (factor - 1.0).abs() > f32::EPSILON {
                view.zoom_about(glass, pointer, factor);
            }
        }

        let mut stage_ui = ui.new_child(egui::UiBuilder::new().max_rect(stage));
        stage_ui.set_clip_rect(glass);
        let background = stage_ui.interact(stage, Id::unique("stage_background"), Sense::click_and_drag());
        if background.clicked() {
            self.settings.deselect();
        }
        if background.double_clicked() {
            self.settings.view = PreviewView::default();
        }
        if background.dragged() && self.settings.view.zoom > 1.0 {
            let size = self.settings.view.rect(glass).size();
            self.settings.view.center -= background.drag_delta() / size;
            self.settings.view.clamp();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }

        self.process_drag(ui.ctx(), glass);
        groups::arrange(&mut self.config, self.screen);

        paint_monitor(ui.painter(), glass, self.screen, ui.ctx().pixels_per_point());
        let painter = stage_ui.painter().clone();
        let view = self.settings.view.rect(glass);
        match self.background_texture(ui.ctx()) {
            Some((texture, tint)) => paint_image(&painter, view, &texture, tint),
            None => paint_backdrop(&painter, view),
        }
        self.canvas_widgets(&mut stage_ui, &painter, glass, actions);
        self.paint_new_card_ghost(ui.ctx(), glass, pal);

        ui.allocate_rect(stage, Sense::hover());
        ui.add_space(4.0);
        ui.label(RichText::new(self.canvas_hint()).size(12.0).color(pal.secondary));
        self.paint_toast(ui, stage);
    }

    fn canvas_hint(&self) -> &'static str {
        match self.settings.drag.as_ref().map(|d| d.mode) {
            Some(DragMode::Move | DragMode::New(_)) => tr(
                "Upuść przy krawędzi albo w rogu · środek lub Alt = dowolne miejsce · Shift = bez przyciągania · Esc = anuluj",
                "Drop at an edge or corner · center or Alt = anywhere · Shift = no snapping · Esc = cancel",
            ),
            Some(DragMode::Resize) => tr("Shift = bez przyciągania · Esc = anuluj", "Shift = no snapping · Esc = cancel"),
            Some(DragMode::Group(_)) => tr("Upuść grupę w innym miejscu ekranu · Esc = anuluj", "Drop the group elsewhere on the screen · Esc = cancel"),
            None if self.settings.selected.is_some() => tr(
                "Róg karty = rozmiar · strzałki = przesuń · Del = usuń · Ctrl+Z = cofnij · Esc = odznacz",
                "Card corner = resize · arrows = move · Del = delete · Ctrl+Z = undo · Esc = deselect",
            ),
            None => tr(
                "Przeciągnij kartę lub podpis grupy do rogu albo krawędzi · kliknij, żeby ustawić · kółko = powiększenie",
                "Drag a card or a group label to a corner or edge · click to edit · wheel = zoom",
            ),
        }
    }

    pub(super) fn undo(&mut self) {
        if self.settings.history.undo(&mut self.config) {
            self.after_history_step();
        }
    }

    pub(super) fn redo(&mut self) {
        if self.settings.history.redo(&mut self.config) {
            self.after_history_step();
        }
    }

    fn after_history_step(&mut self) {
        self.drop_stale_selection();
        self.mark_dirty();
    }

    // ---------------------------------------------------------------- przeciaganie

    /// Zaczyna przeciaganie kafelka nowej karty z panelu bocznego.
    pub(super) fn start_new_card_drag(&mut self, metric: Metric, pointer: Pos2) {
        self.settings.drag = Some(Drag {
            id: 0,
            mode: DragMode::New(metric),
            start: Rect::ZERO,
            press: pointer,
            scale: 1.0,
            grab: Vec2::ZERO,
            before: self.layout_snapshot(),
        });
    }

    fn layout_snapshot(&self) -> CardLayout {
        CardLayout { widgets: self.config.widgets.clone(), groups: self.config.groups.clone() }
    }

    pub(super) fn cancel_drag(&mut self) {
        if let Some(drag) = self.settings.drag.take() {
            drag.before.restore(&mut self.config);
            if let DragMode::Group(origin) = drag.mode {
                self.settings.selected_group = Some(origin);
            }
            self.settings.guides.clear();
            self.drop_stale_selection();
        }
    }

    fn process_drag(&mut self, ctx: &egui::Context, glass: Rect) {
        let Some(drag) = self.settings.drag.take() else { return };
        let (down, pointer, alt, shift) =
            ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.modifiers.alt, i.modifiers.shift));
        let Some(pointer) = pointer.filter(|_| down) else {
            self.settings.guides.clear();
            if !matches!(drag.mode, DragMode::New(_)) {
                self.mark_dirty();
            }
            return;
        };
        ctx.set_cursor_icon(if drag.mode == DragMode::Resize { CursorIcon::ResizeNwSe } else { CursorIcon::Grabbing });
        self.settings.guides.clear();
        match drag.mode {
            DragMode::New(metric) => {
                if glass.contains(pointer) {
                    self.apply_action(WidgetAction::Add(metric, WidgetKind::Graph));
                    // Od tej chwili to zwykle przesuwanie dodanej (zaznaczonej) karty.
                    self.settings.drag =
                        Some(Drag { id: self.settings.selected.unwrap_or(0), mode: DragMode::Move, ..drag });
                    self.process_drag(ctx, glass);
                    return;
                }
            }
            DragMode::Move => self.drag_card(&drag, pointer, glass, alt, shift),
            DragMode::Resize => self.drag_corner(&drag, pointer, shift),
            DragMode::Group(origin) => {
                let target = Anchor::at(pointer, self.settings.view.rect(glass));
                drag.before.clone().restore(&mut self.config);
                let target = if target == Anchor::Free { origin } else { target };
                groups::move_group(&mut self.config, origin, target);
                self.settings.selected_group = Some(target);
            }
        }
        self.settings.drag = Some(drag);
    }

    fn drag_card(&mut self, drag: &Drag, pointer: Pos2, glass: Rect, alt: bool, shift: bool) {
        let screen = self.screen;
        let geometry = self.geometry(glass);
        let cell = Anchor::at(pointer, geometry.view);
        let center = pointer - drag.grab * geometry.scale();
        if !alt && cell != Anchor::Free {
            let target = geometry.edge_point(center, cell, screen);
            groups::place_in_group(&mut self.config, drag.id, cell, target, screen);
            return;
        }
        let others: Vec<Rect> = self.config.widgets.iter().filter(|w| w.id != drag.id).map(widget_rect).collect();
        let snap = self.snap_settings(shift);
        let compact = self.config.preview_compact;
        let Some(widget) = self.config.widgets.iter_mut().find(|w| w.id == drag.id) else { return };
        let size = Vec2::from(widget.size);
        let target = ((center - geometry.view.min) / geometry.view.size()).clamp(Vec2::ZERO, Vec2::splat(1.0));
        let center = groups::center_for_preview(target, size, &others, screen, compact);
        let (snapped, guides) = snap_move(Rect::from_center_size(center, size), &others, screen, snap);
        widget.anchor = Anchor::Free;
        widget.pos = clamp_to_screen(snapped, screen).min.into();
        self.settings.guides = guides;
    }

    fn drag_corner(&mut self, drag: &Drag, pointer: Pos2, shift: bool) {
        let screen = self.screen;
        let others: Vec<Rect> = self.config.widgets.iter().filter(|w| w.id != drag.id).map(widget_rect).collect();
        let snap = self.snap_settings(shift);
        let Some(widget) = self.config.widgets.iter_mut().find(|w| w.id == drag.id) else { return };
        let min_size = Vec2::from(widget.kind.min_size());
        let delta = (pointer - drag.press) / drag.scale * handle_direction(widget.anchor);
        if widget.anchor == Anchor::Free {
            let wanted = Rect::from_min_size(drag.start.min, drag.start.size() + delta);
            let (snapped, guides) = snap_resize(wanted, min_size, &others, screen, snap);
            let snapped = clamp_to_screen(snapped, screen);
            widget.pos = snapped.min.into();
            widget.size = snapped.size().into();
            self.settings.guides = guides;
        } else {
            let mut size = drag.start.size() + delta;
            if let Some(grid) = snap.grid {
                size = (size / grid).round() * grid;
            }
            widget.size = size.clamp(min_size, screen.size()).into();
        }
        // Pasek kompaktowy: wysokosc ustala czcionke (i wraca do wysokosci tej czcionki).
        if widget.kind == WidgetKind::Strip {
            widget.strip.font_size = config::strip_font_for_height(widget.size[1]);
            widget.size[1] = config::strip_height(widget.strip.font_size);
        }
    }

    fn snap_settings(&self, off: bool) -> SnapSettings {
        SnapSettings {
            grid: (self.config.snap_to_grid && !off).then_some(self.config.grid_size),
            edge_distance: (self.config.snap_to_edges && !off).then_some(self.config.snap_distance),
            gap: self.config.grid_size,
        }
    }

    // ---------------------------------------------------------------- karty na podgladzie

    fn canvas_widgets(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, glass: Rect, actions: &mut Vec<WidgetAction>) {
        let ctx = ui.ctx().clone();
        let geometry = self.geometry(glass);
        let scale = geometry.scale();
        let pointer = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        let press = ctx.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
        let mut hovered = None;
        let mut started = None;

        for widget in &self.config.widgets {
            let id = widget.id;
            let view = geometry.rect(widget_rect(widget));
            let egui_id = Id::unique(("canvas_widget", id));
            let body = ui.interact(view, egui_id, Sense::click_and_drag());
            let handle_rect = Rect::from_center_size(handle_corner(view, widget.anchor), Vec2::splat(RESIZE_HANDLE * 1.5));
            let handle = (!widget.pinned).then(|| ui.interact(handle_rect, egui_id.with("resize"), Sense::drag()));
            let on_handle = handle.as_ref().is_some_and(|h| h.hovered());
            if body.hovered() || on_handle {
                hovered = Some(id);
                ctx.set_cursor_icon(match (widget.pinned, on_handle) {
                    (true, _) => CursorIcon::PointingHand,
                    (_, true) if handle_direction(widget.anchor).x * handle_direction(widget.anchor).y > 0.0 => CursorIcon::ResizeNwSe,
                    (_, true) => CursorIcon::ResizeNeSw,
                    _ => CursorIcon::Grab,
                });
            }
            if body.clicked() || body.secondary_clicked() || body.drag_started() {
                self.settings.select_card(id);
            }
            let mode = if handle.as_ref().is_some_and(|h| h.drag_started()) {
                Some(DragMode::Resize)
            } else {
                (body.drag_started() && !widget.pinned).then_some(DragMode::Move)
            };
            if let Some(mode) = mode {
                started = Some((id, mode, widget_rect(widget), (press - view.center()) / scale));
            }
            let (pinned, kind, metric, free) = (widget.pinned, widget.kind, widget.metric, widget.anchor == Anchor::Free);
            body.context_menu(|ui| widget_context_menu(ui, id, pinned, kind, metric, free, actions));
        }
        if let Some((id, mode, start, grab)) = started
            && self.settings.drag.is_none()
        {
            self.settings.select_card(id);
            self.settings.drag = Some(Drag { id, mode, start, press, scale, grab, before: self.layout_snapshot() });
        }

        let drag = self.settings.drag.as_ref().map(|d| (d.id, d.mode, d.grab));
        if matches!(drag, Some((_, DragMode::Move | DragMode::New(_) | DragMode::Group(_), _))) {
            let free = matches!(drag, Some((_, DragMode::Move, _))) && ctx.input(|i| i.modifiers.alt);
            let target = if free { Anchor::Free } else { Anchor::at(pointer, geometry.view) };
            paint_zones(painter, geometry.view, target, !matches!(drag, Some((_, DragMode::Group(_), _))));
        }
        let mut floating = None;
        for (index, widget) in self.config.widgets.iter().enumerate() {
            let view = geometry.rect(widget_rect(widget));
            if let Some((id, DragMode::Move, grab)) = drag
                && id == widget.id
                && widget.anchor != Anchor::Free
            {
                // Karta leci za kursorem, a w grupie widac jej przyszle miejsce.
                paint_dashed(painter, view, widgets::accent_color(widget));
                floating = Some((widget, Rect::from_center_size(pointer - grab * scale, view.size())));
                continue;
            }
            self.paint_widget_at(&ctx, painter, widget, view, scale);
            if groups::clashes(&self.config.widgets, index) {
                painter.rect_stroke(view.expand(1.0), CornerRadius::same(8), Stroke::new(1.5, CLASH_COLOR), StrokeKind::Outside);
            }
            paint_selection(painter, view, widget, self.settings.selected == Some(widget.id), hovered == Some(widget.id) && drag.is_none());
        }
        if let Some((widget, view)) = floating {
            self.paint_widget_at(&ctx, painter, widget, view, scale);
            paint_selection(painter, view, widget, true, false);
        }
        let stroke = Stroke::new(1.5, GUIDE_COLOR);
        for guide in &self.settings.guides {
            match *guide {
                Guide::Vertical(x) => painter.vline(geometry.point(pos2(x, 0.0)).x, geometry.view.y_range(), stroke),
                Guide::Horizontal(y) => painter.hline(geometry.view.x_range(), geometry.point(pos2(0.0, y)).y, stroke),
            };
        }
        if drag.is_none() {
            self.group_handles(ui, painter, &geometry, glass);
        }
    }

    /// Ramki grup z uchwytem do przeniesienia calej grupy; klik uchwytu otwiera jej ustawienia.
    fn group_handles(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, geometry: &Geometry, glass: Rect) {
        for anchor in Anchor::EDGES {
            let members = self.config.widgets.iter().filter(|w| w.anchor == anchor);
            let Some(frame) = members.map(|w| geometry.rect(widget_rect(w))).reduce(Rect::union) else { continue };
            let selected = self.settings.selected_group == Some(anchor);
            let galley = painter.layout_no_wrap(
                format!("{} {}", crate::icons::DOTS, anchor.label()),
                FontId::proportional(11.5),
                Color32::WHITE,
            );
            let size = galley.size() + vec2(16.0, 6.0);
            let below = anchor.sides().1 < 1;
            let y = if below { frame.bottom() + 8.0 + size.y * 0.5 } else { frame.top() - 8.0 - size.y * 0.5 };
            let (half, room) = (size * 0.5, glass.shrink(3.0));
            if !room.intersects(frame) {
                continue;
            }
            let center = pos2(
                frame.center().x.clamp(room.left() + half.x, room.right() - half.x),
                y.clamp(room.top() + half.y, room.bottom() - half.y),
            );
            let pill = Rect::from_center_size(center, size);
            let response = ui
                .interact(pill, Id::unique(("group_handle", anchor)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab);
            let active = selected || response.hovered();
            let color = if active { GUIDE_COLOR } else { Color32::from_white_alpha(70) };
            painter.rect_stroke(frame.expand(5.0), CornerRadius::same(10), Stroke::new(if active { 1.5 } else { 1.0 }, color), StrokeKind::Outside);
            let fill = if active { Color32::from_rgb(0, 96, 140) } else { Color32::from_black_alpha(170) };
            painter.rect_filled(pill, size.y * 0.5, fill);
            painter.galley(pill.center() - galley.size() * 0.5, galley, Color32::WHITE);
            if response.clicked() || response.drag_started() {
                self.settings.select_group(anchor);
            }
            if response.drag_started() && self.settings.drag.is_none() {
                self.settings.drag = Some(Drag {
                    id: 0,
                    mode: DragMode::Group(anchor),
                    start: frame,
                    press: center,
                    scale: geometry.scale(),
                    grab: Vec2::ZERO,
                    before: self.layout_snapshot(),
                });
            }
        }
    }

    /// Podpis nowej karty przy kursorze, dopoki nie wjedzie na ekran.
    fn paint_new_card_ghost(&self, ctx: &egui::Context, glass: Rect, pal: &Palette) {
        let Some(DragMode::New(metric)) = self.settings.drag.as_ref().map(|d| d.mode) else { return };
        let Some(pointer) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("new_card_ghost")));
        painter.rect_stroke(glass.expand(3.0), 6.0, Stroke::new(2.0, pal.accent), StrokeKind::Outside);
        let galley = painter.layout_no_wrap(metric.label().to_owned(), FontId::proportional(14.0), Color32::WHITE);
        let rect = Rect::from_center_size(pointer, galley.size() + vec2(24.0, 14.0));
        painter.rect_filled(rect, 9.0, pal.accent);
        painter.galley(rect.center() - galley.size() * 0.5, galley, Color32::WHITE);
    }

    // ---------------------------------------------------------------- tlo i komunikaty

    /// Menu "Tlo": zrzut z gry z pliku lub schowka, powrot do tapety.
    fn background_menu(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let dir = config::config_dir();
        let mut stored: Option<Result<String, String>> = None;
        ui.menu_button(RichText::new(tr("Tło", "Background")).color(pal.accent), |ui| {
            if ui.button(tr("Zrzut z gry z pliku…", "Game screenshot from file…")).clicked() {
                ui.close();
                if let Some(path) = screenshot::pick_image_file() {
                    // Najpierw sprawdzamy, czy obraz sie dekoduje - dopiero potem kopiujemy.
                    stored = Some(screenshot::load_image(&path).and_then(|_| screenshot::store_file(&path, &dir)));
                }
            }
            if ui
                .button(tr("Zrzut ze schowka", "Screenshot from clipboard"))
                .on_hover_text(tr("Zrzut w grze: PrintScreen albo Win+Shift+S", "In game: PrintScreen or Win+Shift+S"))
                .clicked()
            {
                ui.close();
                stored = Some(screenshot::clipboard_image().and_then(|image| screenshot::store_image(&image, &dir)));
            }
            if !self.config.preview_background.is_empty()
                && ui.button(tr("Wróć do tapety pulpitu", "Back to desktop wallpaper")).clicked()
            {
                ui.close();
                screenshot::clear(&dir);
                self.config.preview_background.clear();
                self.settings.background = None;
                self.mark_dirty();
            }
        });
        match stored {
            Some(Ok(name)) => {
                self.config.preview_background = name;
                // Ta sama nazwa pliku moze miec nowa zawartosc - wymuszamy ponowne wczytanie.
                self.settings.background = None;
                self.mark_dirty();
                self.status = Some((tr("Wczytano zrzut jako tło podglądu", "Screenshot loaded as preview background").to_owned(), false));
            }
            Some(Err(err)) => self.status = Some((err, true)),
            None => {}
        }
    }

    /// Zrzut z gry albo tapeta pulpitu (wczytywane raz) i przyciemnienie, z ktorym je rysowac.
    fn background_texture(&mut self, ctx: &egui::Context) -> Option<(egui::TextureHandle, Color32)> {
        let name = self.config.preview_background.clone();
        if self.settings.background.as_ref().is_none_or(|(loaded, _)| *loaded != name) {
            let image = if name.is_empty() {
                // W trybie demo (zrzuty do README) bez prywatnej tapety.
                if cfg!(debug_assertions) && std::env::var_os("ARTVITALS_DEMO").is_some() { None } else { screenshot::wallpaper() }
            } else {
                match screenshot::load_image(&config::config_dir().join(&name)) {
                    Ok(image) => Some(image),
                    Err(err) => {
                        log::warn!("Tlo podgladu: {err}");
                        self.status = Some((err, true));
                        None
                    }
                }
            };
            let texture = image.map(|image| ctx.load_texture("preview_background", image, egui::TextureOptions::LINEAR));
            self.settings.background = Some((name.clone(), texture));
        }
        let texture = self.settings.background.as_ref().and_then(|(_, texture)| texture.clone())?;
        // Zrzut z gry pokazuje, co karta zaslania - przyciemniamy go tylko troche.
        Some((texture, Color32::from_gray(if name.is_empty() { 165 } else { 225 })))
    }

    fn paint_toast(&mut self, ui: &egui::Ui, stage: Rect) {
        let Some((message, is_error, since)) = &self.settings.toast else { return };
        if since.elapsed() > super::settings::TOAST_DURATION {
            self.settings.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let painter = ui.painter();
        let font = FontId::proportional(13.5);
        let color = if *is_error { Color32::from_rgb(255, 120, 110) } else { Color32::from_rgb(120, 220, 150) };
        let galley = painter.layout(message.clone(), font, color, (stage.width() - 120.0).max(200.0));
        let size = galley.size() + vec2(32.0, 16.0);
        let rect = Rect::from_center_size(pos2(stage.center().x, stage.bottom() - 20.0 - size.y * 0.5), size);
        painter.rect_filled(rect, CornerRadius::same((size.y * 0.5) as u8), Color32::from_black_alpha(230));
        painter.galley(rect.center() - galley.size() * 0.5, galley, color);
    }
}

/// W ktora strone karta rosnie przy ciagnieciu rogu: zawsze od swojej krawedzi do srodka ekranu.
fn handle_direction(anchor: Anchor) -> Vec2 {
    let (x, y) = anchor.sides();
    vec2(if x == 1 { -1.0 } else { 1.0 }, if y == 1 { -1.0 } else { 1.0 })
}

fn handle_corner(card: Rect, anchor: Anchor) -> Pos2 {
    let direction = handle_direction(anchor);
    card.center() + card.size() * 0.5 * direction - direction * RESIZE_HANDLE * 0.5
}

/// Obudowa monitora z podstawka i podpisem na dolnej ramce.
fn paint_monitor(painter: &egui::Painter, glass: Rect, screen: Rect, pixels_per_point: f32) {
    let body = Rect::from_min_max(glass.min - Vec2::splat(BEZEL), pos2(glass.right() + BEZEL, glass.bottom() + CHIN));
    let x = body.center().x;
    let neck_top = body.bottom() - 2.0;
    let base_y = body.bottom() + STAND - 10.0;
    painter.add(Shape::convex_polygon(
        vec![pos2(x - 38.0, neck_top), pos2(x + 38.0, neck_top), pos2(x + 48.0, base_y), pos2(x - 48.0, base_y)],
        Color32::from_rgb(38, 40, 46),
        Stroke::NONE,
    ));
    let base = Rect::from_center_size(pos2(x, base_y + 3.0), vec2(230.0, 9.0));
    painter.rect_filled(base, 4.5, Color32::from_rgb(62, 65, 73));
    painter.rect_filled(body, CornerRadius::same(14), Color32::from_rgb(24, 25, 29));
    painter.rect_stroke(body, CornerRadius::same(14), Stroke::new(1.5, Color32::from_rgb(92, 96, 106)), StrokeKind::Inside);
    let size = screen.size() * pixels_per_point;
    let caption = format!("{}  ·  {:.0} × {:.0}", tr("TWÓJ EKRAN", "YOUR SCREEN"), size.x, size.y);
    let center = pos2(x, glass.bottom() + CHIN * 0.5);
    let text = painter.text(center, Align2::CENTER_CENTER, caption, FontId::proportional(12.5), Color32::from_gray(205));
    painter.circle_filled(pos2(text.left() - 12.0, center.y), 3.0, Color32::from_rgb(120, 226, 84));
}

fn paint_backdrop(painter: &egui::Painter, screen: Rect) {
    let mut mesh = Mesh::default();
    let (top, bottom) = (Color32::from_rgb(46, 76, 118), Color32::from_rgb(14, 20, 32));
    mesh.colored_vertex(screen.left_top(), top);
    mesh.colored_vertex(screen.right_top(), top);
    mesh.colored_vertex(screen.left_bottom(), bottom);
    mesh.colored_vertex(screen.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(mesh);
}

/// Obraz wypelniajacy ekran w calosci (przy innych proporcjach przyciety po srodku).
fn paint_image(painter: &egui::Painter, screen: Rect, texture: &egui::TextureHandle, tint: Color32) {
    let [w, h] = texture.size().map(|v| v as f32);
    let ratio = (screen.width() / screen.height()) / (w / h);
    let span = if ratio < 1.0 { vec2(ratio, 1.0) } else { vec2(1.0, 1.0 / ratio) };
    painter.image(texture.id(), screen, Rect::from_center_size(pos2(0.5, 0.5), span), tint);
}

/// Pola 3x3, w ktorych mozna upuscic karte.
fn paint_zones(painter: &egui::Painter, view: Rect, target: Anchor, with_center: bool) {
    let cell = view.size() / 3.0;
    for (i, anchor) in Anchor::CELLS.into_iter().enumerate() {
        if anchor == Anchor::Free && !with_center {
            continue;
        }
        let min = view.min + vec2((i % 3) as f32, (i / 3) as f32) * cell;
        let rect = Rect::from_min_size(min, cell).shrink(4.0);
        let active = anchor == target;
        let fill = if active { GUIDE_COLOR.gamma_multiply(0.22) } else { Color32::from_black_alpha(70) };
        painter.rect_filled(rect, 8.0, fill);
        let stroke = if active { Stroke::new(2.0, GUIDE_COLOR) } else { Stroke::new(1.0, Color32::from_white_alpha(45)) };
        painter.rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);
        let color = if active { Color32::WHITE } else { Color32::from_white_alpha(120) };
        painter.text(rect.center(), Align2::CENTER_CENTER, anchor.label(), FontId::proportional(13.0), color);
    }
}

fn paint_dashed(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.rect_filled(rect, 6.0, color.gamma_multiply(0.12));
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    painter.extend(Shape::dashed_line(&corners, Stroke::new(1.5, color), 6.0, 4.0));
}

fn paint_selection(painter: &egui::Painter, rect: Rect, widget: &config::WidgetConfig, selected: bool, hovered: bool) {
    let accent = widgets::accent_color(widget);
    let radius = CornerRadius::same(9);
    if selected {
        painter.rect_stroke(rect.expand(2.0), radius, Stroke::new(2.5, accent), StrokeKind::Outside);
    } else if hovered {
        painter.rect_stroke(rect.expand(2.0), radius, Stroke::new(1.5, Color32::from_white_alpha(150)), StrokeKind::Outside);
    }
    if widget.pinned {
        paint_pin_badge(painter, pos2(rect.right() - 10.0, rect.top() + 10.0), accent);
    } else if selected || hovered {
        // Uchwyt zmiany rozmiaru: trzy ukosne kreski w rogu od strony srodka ekranu.
        let direction = handle_direction(widget.anchor);
        let corner = rect.center() + rect.size() * 0.5 * direction - direction * 3.0;
        let stroke = Stroke::new(1.8, Color32::from_white_alpha(200));
        for i in 1..=3 {
            let d = i as f32 * 3.5;
            painter.line_segment([corner - vec2(d * direction.x, 0.0), corner - vec2(0.0, d * direction.y)], stroke);
        }
    }
}

/// Znaczek przypiecia (klodka) w rogu karty.
fn paint_pin_badge(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_filled(center, 8.0, Color32::from_black_alpha(190));
    let body = Rect::from_center_size(center + vec2(0.0, 1.5), vec2(7.0, 5.0));
    painter.rect_filled(body, CornerRadius::same(1), color);
    let shackle = Rect::from_center_size(center + vec2(0.0, -2.0), vec2(4.5, 5.5));
    painter.rect_stroke(shackle, CornerRadius::same(2), Stroke::new(1.3, color), StrokeKind::Middle);
}

fn widget_context_menu(
    ui: &mut egui::Ui,
    id: u64,
    pinned: bool,
    kind: WidgetKind,
    metric: Metric,
    free: bool,
    actions: &mut Vec<WidgetAction>,
) {
    if ui.button(if pinned { tr("Odepnij", "Unpin") } else { tr("Przypnij", "Pin") }).clicked() {
        actions.push(WidgetAction::TogglePin(id));
        ui.close();
    }
    ui.menu_button(tr("Typ karty", "Card type"), |ui| {
        for option in WidgetKind::for_metric(metric) {
            if ui.selectable_label(option == kind, option.label()).clicked() {
                actions.push(WidgetAction::SetKind(id, option));
                ui.close();
            }
        }
    });
    ui.menu_button(tr("Metryka", "Metric"), |ui| {
        for option in Metric::ALL {
            if ui.selectable_label(option == metric, option.label()).clicked() {
                actions.push(WidgetAction::SetMetric(id, option));
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button(tr("Duplikuj", "Duplicate")).clicked() {
        actions.push(WidgetAction::Duplicate(id));
        ui.close();
    }
    if free && ui.button(tr("Na wierzch", "Bring to front")).clicked() {
        actions.push(WidgetAction::BringToFront(id));
        ui.close();
    }
    if ui.button(tr("Usuń", "Delete")).clicked() {
        actions.push(WidgetAction::Delete(id));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(2560.0, 1440.0))
    }

    #[test]
    fn monitor_fits_stage_and_keeps_proportions() {
        for size in [vec2(900.0, 700.0), vec2(560.0, 520.0), vec2(1600.0, 400.0)] {
            let stage = Rect::from_min_size(pos2(18.0, 60.0), size);
            let glass = monitor_glass(stage, screen());
            assert!((glass.width() / glass.height() - 2560.0 / 1440.0).abs() < 0.01);
            let body = Rect::from_min_max(glass.min - Vec2::splat(BEZEL), glass.max + vec2(BEZEL, CHIN + STAND));
            assert!(stage.expand(0.5).contains_rect(body), "{size:?}");
        }
    }

    #[test]
    fn zoom_keeps_point_under_pointer_and_never_shows_outside() {
        let glass = Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 450.0));
        let mut view = PreviewView::default();
        let pointer = pos2(400.0, 200.0);
        let fraction = |view: &PreviewView| (pointer - view.rect(glass).min) / view.rect(glass).size();
        let before = fraction(&view);
        view.zoom_about(glass, pointer, 2.0);
        assert!((fraction(&view) - before).length() < 0.001);
        view.zoom_about(glass, glass.min, 0.01);
        assert_eq!(view.rect(glass), glass);
    }

    #[test]
    fn edge_coordinates_ignore_shortened_space() {
        let card = Rect::from_min_size(pos2(2344.0, 1324.0), vec2(200.0, 100.0));
        let view = Rect::from_min_size(pos2(10.0, 20.0), vec2(800.0, 450.0));
        let geometry = Geometry { view, map: ScreenMap::new(&[card], screen(), true) };
        let shown = geometry.rect(card).center();
        let back = geometry.edge_point(shown, Anchor::BottomRight, screen());
        assert!((back - card.center()).length() < 0.5, "{back:?}");
    }
}

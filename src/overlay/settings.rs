//! Okno konfiguracji (zwykle okno na pulpicie, poza gra).
//!
//! Po lewej podglad monitora z przeciaganiem kart (`canvas`), po prawej panel (`panel`): uklady, lista
//! kart i ustawienia zaznaczonej karty albo grupy. Dodawanie karty z pelnej listy, ustawienia ogolne
//! i czujniki otwieraja sie w wyskakujacym oknie nad rozmytym tlem.
//! Zmiany dzialaja od razu; cofanie kart i grup - `history` (Ctrl+Z).

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Event, FontId, Frame, Id, Key, Margin, Modifiers, Rect, RichText,
    Sense, Stroke, StrokeKind, Vec2, ViewportBuilder, ViewportId, vec2,
};

use super::app::{OverlayApp, WidgetAction, clamp_to_screen};
use super::blur::BackdropBlur;
use super::canvas::{Drag, PreviewView};
use super::groups;
use super::history::History;
use super::hotkey::{HotkeySlot, hotkey_parts, hotkey_string, selectable_keys, split_hotkey};
use super::layout::Guide;
use super::ui_kit::{self, Leading, Palette, SheetButton};
use crate::autostart;
use crate::config::{
    self, Anchor, Config, ExtraChart, LayoutPreset, PanelTheme, WidgetConfig, WidgetFooter, WidgetIcon, WidgetKind,
    default_accent, default_icon,
};
use crate::i18n::{LanguageSetting, tr};
use crate::metrics::{Device, Metric};
use crate::recording::compare::{self, Entry};
use crate::recording;
use crate::update::State;
use crate::whats_new;
use crate::widgets;

const SIDEBAR_WIDTH: f32 = 380.0;
/// Szerokosc wyskakujacego okna: ~40% okna programu, nie mniej niz `SHEET_MIN_WIDTH`.
const SHEET_WIDTH_RATIO: f32 = 0.4;
const SHEET_MIN_WIDTH: f32 = 460.0;
/// Po jakim czasie od otwarcia okna pokazac liste zmian po aktualizacji.
const WHATS_NEW_DELAY: Duration = Duration::from_millis(700);
pub(super) const TOAST_DURATION: Duration = Duration::from_secs(5);
/// Tytul okna konfiguracji - po nim `win32::capture_window` odnajduje okno do zrzutu.
/// Zalezy od jezyka; egui zmienia tytul okna po zmianie jezyka.
pub(super) fn settings_title() -> &'static str {
    tr("ArtVitals — konfiguracja", "ArtVitals — settings")
}
/// Wysokosc wyskakujacego okna jako czesc wysokosci okna programu: co najmniej 70%,
/// przy dluzszej tresci rosnie do 90%, dalej tresc sie przewija.
const SHEET_MIN_HEIGHT_RATIO: f32 = 0.7;
const SHEET_MAX_HEIGHT_RATIO: f32 = 0.9;
/// Wysokosc naglowka i marginesow okna (poza przewijana trescia).
const SHEET_CHROME_HEIGHT: f32 = 78.0;
/// Podglad karty w oknie ustawien: margines, maks. powiekszenie i granice wysokosci ramki.
const PREVIEW_PADDING: f32 = 24.0;
const PREVIEW_MAX_ZOOM: f32 = 1.6;
const PREVIEW_MIN_HEIGHT: f32 = 170.0;
const PREVIEW_MAX_HEIGHT: f32 = 460.0;

pub fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("art_vitals_settings")
}

/// Co jest konfigurowane w wyskakujacym oknie.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sheet {
    AddWidget,
    General,
    Sensors,
    /// Wybor dwoch nagran do porownania.
    Compare,
    /// Lista zmian; `true` = sama po aktualizacji (tylko nowe), `false` = otwarta z panelu.
    WhatsNew(bool),
}

pub struct SettingsState {
    pub selected: Option<u64>,
    /// Zaznaczona grupa kart (wyklucza sie z `selected`).
    pub(super) selected_group: Option<Anchor>,
    pub(super) drag: Option<Drag>,
    pub(super) guides: Vec<Guide>,
    pub(super) history: History,
    /// Biezacy krok przewodnika (`guide`).
    pub(super) guide: Option<usize>,
    /// Uklad wybrany recznie do edycji (`Some(None)` = glowny); `None` = wedlug uruchomionej gry.
    pub(super) layout_pick: Option<Option<String>>,
    /// Polozenie monitora i panelu z ostatniej klatki - do podswietlenia w przewodniku.
    pub(super) monitor_rect: Option<Rect>,
    pub(super) sidebar_rect: Option<Rect>,
    recording_hotkey: Option<HotkeySlot>,
    /// Skroty ukladane "z klockow" (modyfikatory + klawisz), osobno dla kazdego skrotu.
    hotkey_drafts: [Option<(Modifiers, Option<Key>)>; HotkeySlot::ALL.len()],
    pub(super) sheet: Option<Sheet>,
    blur: BackdropBlur,
    /// Stan powiekszenia i przesuniecia podgladu ekranu.
    pub(super) view: PreviewView,
    add_metric: Metric,
    add_kind: WidgetKind,
    pub(super) toast: Option<(String, bool, Instant)>,
    /// Licznik otwarc okna - nowe id przewijania przy kazdym otwarciu, zeby okno startowalo od gory.
    sheet_generation: u64,
    /// Cala konfiguracja z chwili otwarcia ustawien ogolnych - "Anuluj" ja przywraca.
    general_snapshot: Option<Config>,
    /// Od kiedy widac okno (liczone tylko do pokazania listy zmian).
    shown_since: Option<Instant>,
    /// Nagrania z dysku i wybrana para (przed, po) w oknie porownania.
    compare: (Vec<Entry>, Option<(usize, usize)>),
    /// Wczytane tlo podgladu: (nazwa pliku z konfiguracji, pusta = tapeta; tekstura albo brak obrazu).
    pub(super) background: Option<(String, Option<egui::TextureHandle>)>,
    /// Jednorazowe przewiniecie okna edycji karty do sekcji paska kompaktowego (zrzuty do README).
    pub(super) scroll_to_strip_section: bool,
    /// Ostatnio odczytany stan autostartu (`None` - jeszcze nie odczytany).
    autostart: Option<Result<autostart::Status, String>>,
    /// Trwajaca operacja na zadaniu autostartu (odczyt albo zmiana, w tle).
    autostart_job: Option<autostart::Job>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            selected: None,
            selected_group: None,
            drag: None,
            guides: Vec::new(),
            history: History::default(),
            guide: None,
            layout_pick: None,
            monitor_rect: None,
            sidebar_rect: None,
            recording_hotkey: None,
            hotkey_drafts: [None; HotkeySlot::ALL.len()],
            sheet: None,
            blur: BackdropBlur::default(),
            view: PreviewView::default(),
            add_metric: Metric::CpuLoad,
            add_kind: WidgetKind::Graph,
            toast: None,
            sheet_generation: 0,
            general_snapshot: None,
            shown_since: None,
            compare: Default::default(),
            background: None,
            scroll_to_strip_section: false,
            autostart: None,
            autostart_job: None,
        }
    }
}

impl SettingsState {
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn reset_interaction(&mut self) {
        self.guides.clear();
        self.shown_since = None;
        self.layout_pick = None;
        self.recording_hotkey = None;
        self.sheet = None;
        self.blur.clear();
    }

    pub(super) fn select_card(&mut self, id: u64) {
        self.selected = Some(id);
        self.selected_group = None;
    }

    pub(super) fn select_group(&mut self, anchor: Anchor) {
        self.selected = None;
        self.selected_group = Some(anchor);
    }

    pub(super) fn deselect(&mut self) {
        self.selected = None;
        self.selected_group = None;
    }

    /// Czy podglad reaguje na mysz i klawiature (nie zaslania go okno ani przewodnik).
    pub(super) fn canvas_active(&self) -> bool {
        self.sheet.is_none() && self.guide.is_none()
    }

    pub(super) fn open_sheet(&mut self, sheet: Sheet) {
        if sheet == Sheet::General {
            // Zadanie mogl zmienic ktos inny (Harmonogram zadan) - odczyt przy kazdym otwarciu.
            self.autostart = None;
        }
        if sheet == Sheet::Compare {
            let entries = compare::entries(&recording::folder());
            let pair = compare::default_pair(&entries);
            self.compare = (entries, pair);
        }
        self.sheet = Some(sheet);
        self.sheet_generation += 1;
        self.hotkey_drafts = [None; HotkeySlot::ALL.len()];
        self.recording_hotkey = None;
        // Zrzut do rozmycia robimy w nastepnym kroku, gdy klatka jest jeszcze bez okna.
        self.blur.clear();
    }

    fn close_sheet(&mut self) {
        self.sheet = None;
        self.general_snapshot = None;
        self.recording_hotkey = None;
        self.blur.clear();
    }
}

impl OverlayApp {
    pub(super) fn show_settings_window(&mut self, ctx: &egui::Context) {
        let builder = ViewportBuilder::default()
            .with_title(settings_title())
            .with_inner_size([1320.0, 820.0])
            .with_min_inner_size([980.0, 620.0]);
        ctx.show_viewport_immediate(viewport_id(), builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.close_settings();
                return;
            }
            self.settings_ui(ui);
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let pal = ui_kit::palette(self.config.panel_theme);
        if let Some((message, is_error)) = self.status.take() {
            self.settings.toast = Some((message, is_error, Instant::now()));
        }
        if !self.config.guide_seen && self.settings.guide.is_none() {
            self.start_guide();
        }
        if self.settings.canvas_active() && self.just_updated() {
            // Rozmyte tlo to zrzut okna, wiec najpierw musi sie ono narysowac.
            if self.settings.shown_since.get_or_insert_with(Instant::now).elapsed() >= WHATS_NEW_DELAY {
                self.settings.open_sheet(Sheet::WhatsNew(true));
            } else {
                ctx.request_repaint_after(WHATS_NEW_DELAY);
            }
        }
        if self.settings.canvas_active() {
            self.handle_canvas_keyboard(&ctx);
        } else if self.settings.recording_hotkey.is_some() {
            self.handle_hotkey_recording(&ctx);
        }

        let mut actions = Vec::new();
        let sidebar = egui::Panel::right("sidebar")
            .resizable(false)
            .exact_size(SIDEBAR_WIDTH)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal.background).inner_margin(Margin::symmetric(16, 18)))
            .show(ui, |ui| self.sidebar_ui(ui, &pal, &mut actions));
        self.settings.sidebar_rect = Some(sidebar.response.rect);
        egui::CentralPanel::default_margins()
            .frame(Frame::new().fill(pal.background).inner_margin(Margin { left: 18, right: 4, top: 18, bottom: 14 }))
            .show(ui, |ui| self.canvas_ui(ui, &pal, &mut actions));

        // Okno: pierwsza klatka po otwarciu jest bez okna (zrzut do rozmycia), potem tlo + okno.
        if let Some(sheet) = self.settings.sheet {
            if !self.settings.blur.is_captured() {
                self.settings.blur.capture(&ctx, settings_title());
            } else {
                self.settings.blur.paint(&ctx, pal.backdrop_tint);
                self.sheet_ui(&ctx, &pal, sheet, &mut actions);
            }
        }

        for action in actions {
            // Nowy pasek kompaktowy (albo zmiana jego metryki) od razu dostaje szerokosc pod tresc.
            let added_strip = matches!(action, WidgetAction::Add(_, WidgetKind::Strip));
            let fit = match action {
                WidgetAction::SetKind(id, WidgetKind::Strip) | WidgetAction::SetMetric(id, _) => Some(id),
                _ => None,
            };
            self.apply_action(action);
            // Dodana karta jest zaznaczona - tak poznajemy jej id.
            let fit = if added_strip { self.settings.selected } else { fit };
            if let Some(id) = fit {
                self.fit_strip(&ctx, id);
            }
        }
        self.guide_ui(&ctx, &pal);

        // Krok historii dopiero po zakonczonym ruchu: jedno przeciagniecie = jedno cofniecie.
        if self.settings.drag.is_none() && !ctx.input(|i| i.pointer.any_down()) && !ctx.text_edit_focused() {
            self.settings.history.observe(&self.config);
        }
    }

    /// Po zmianie kart poza panelem (cofniecie, inny uklad) zaznaczenie moze wskazywac nieistniejace.
    pub(super) fn drop_stale_selection(&mut self) {
        let widgets = &self.config.widgets;
        if self.settings.selected.is_some_and(|id| !widgets.iter().any(|w| w.id == id)) {
            self.settings.selected = None;
        }
        if self.settings.selected_group.is_some_and(|anchor| !widgets.iter().any(|w| w.anchor == anchor)) {
            self.settings.selected_group = None;
        }
    }

    /// Wybiera gotowy uklad (`None` = wlasny uklad uzytkownika). Karty kazdego ukladu sa osobne.
    pub(super) fn choose_setup(&mut self, ctx: &egui::Context, setup: Option<LayoutPreset>) {
        let key = setup.map(LayoutPreset::key);
        self.config.setup = key.unwrap_or_default().to_owned();
        self.show_layout(ctx, key);
        self.settings.layout_pick = Some(key.map(str::to_owned));
        self.mark_dirty();
    }

    // ---------------------------------------------------------------- klawiatura

    fn handle_canvas_keyboard(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() {
            return;
        }
        let (undo, redo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::CTRL, Key::Y);
            (i.consume_key(Modifiers::CTRL, Key::Z), redo)
        });
        if self.settings.is_dragging() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_drag();
            }
            return;
        }
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.settings.deselect();
            return;
        }
        let delete = ctx.input(|i| i.key_pressed(Key::Delete));
        if delete && let Some(anchor) = self.settings.selected_group {
            self.delete_group(anchor);
            return;
        }
        let Some(id) = self.settings.selected else { return };
        if delete {
            self.apply_action(WidgetAction::Delete(id));
            return;
        }
        let (x, y, shift) = ctx.input(|i| {
            let axis = |minus, plus| f32::from(u8::from(i.key_pressed(plus))) - f32::from(u8::from(i.key_pressed(minus)));
            (axis(Key::ArrowLeft, Key::ArrowRight), axis(Key::ArrowUp, Key::ArrowDown), i.modifiers.shift)
        });
        if (x, y) == (0.0, 0.0) {
            return;
        }
        let screen = self.screen;
        let step = if shift { self.config.grid_size } else { 1.0 };
        let Some(widget) = self.config.widgets.iter_mut().find(|w| w.id == id && !w.pinned) else { return };
        if widget.anchor == Anchor::Free {
            let rect = groups::widget_rect(widget).translate(vec2(x, y) * step);
            widget.pos = clamp_to_screen(rect, screen).min.into();
        } else {
            // W grupie strzalki zmieniaja kolejnosc kart.
            groups::reorder(&mut self.config, id, x + y > 0.0);
        }
        self.mark_dirty();
    }

    fn handle_hotkey_recording(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.settings.recording_hotkey else { return };
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, modifiers)) = captured else { return };
        if key == Key::Escape {
            self.settings.recording_hotkey = None;
            return;
        }
        // Same modyfikatory nie sa zdarzeniem Key, wiec tu zawsze mamy klawisz glowny.
        match hotkey_string(modifiers, key) {
            Some(text) => {
                self.settings.recording_hotkey = None;
                self.apply_hotkey(slot, text);
            }
            None => self.status = Some((tr("Skrót musi zawierać Ctrl, Alt lub Shift", "Shortcut must include Ctrl, Alt or Shift").to_owned(), true)),
        }
    }

    // ---------------------------------------------------------------- panel boczny

    // ---------------------------------------------------------------- wyskakujace okna

    fn sheet_ui(&mut self, ctx: &egui::Context, pal: &Palette, sheet: Sheet, actions: &mut Vec<WidgetAction>) {
        let window_height = ctx.content_rect().height();
        let window_width = ctx.content_rect().width();
        let sheet_width = (window_width * SHEET_WIDTH_RATIO).max(SHEET_MIN_WIDTH).min(window_width - 80.0);
        let min_height = window_height * SHEET_MIN_HEIGHT_RATIO - SHEET_CHROME_HEIGHT;
        let max_height = (window_height * SHEET_MAX_HEIGHT_RATIO - SHEET_CHROME_HEIGHT).max(200.0);
        let modal = egui::Modal::new(Id::unique("settings_sheet"))
            .frame(ui_kit::sheet_frame(pal))
            .backdrop_color(Color32::TRANSPARENT)
            .show(ctx, |ui| {
                ui.set_width(sheet_width);
                let title = match sheet {
                    Sheet::AddWidget => tr("Nowa karta", "New card").to_owned(),
                    Sheet::General => tr("Ogólne", "General").to_owned(),
                    Sheet::Sensors => tr("Czujniki", "Sensors").to_owned(),
                    Sheet::Compare => tr("Porównanie nagrań", "Compare recordings").to_owned(),
                    Sheet::WhatsNew(_) => tr("Co nowego", "What's new").to_owned(),
                };
                // Nowa karta: "Anuluj" / "Dodaj"; ustawienia ogolne: "Anuluj" / "Gotowe" (zmiany widac na zywo, "Anuluj" przywraca stan z otwarcia);
                // czujniki sa tylko do odczytu, wiec maja samo "Gotowe".
                let (cancel, confirm) = match sheet {
                    Sheet::AddWidget => (Some(tr("Anuluj", "Cancel")), tr("Dodaj", "Add")),
                    Sheet::General => (Some(tr("Anuluj", "Cancel")), tr("Gotowe", "Done")),
                    Sheet::Sensors => (None, tr("Gotowe", "Done")),
                    Sheet::Compare if self.settings.compare.1.is_some() => (Some(tr("Anuluj", "Cancel")), tr("Porównaj", "Compare")),
                    Sheet::Compare => (None, tr("Gotowe", "Done")),
                    Sheet::WhatsNew(_) => (None, tr("Gotowe", "Done")),
                };
                let pressed = ui_kit::sheet_header(ui, pal, &title, cancel, confirm);
                // min_scrolled_height gwarantuje minimum, gdy tresc jest dluzsza niz miejsce w oknie;
                // set_min_height w srodku - gdy tresc jest krotka.
                // Pasek przewijania z wlasnym miejscem - plywajacy zaslanial kontrolki po prawej.
                ui.spacing_mut().scroll.floating = false;
                egui::ScrollArea::vertical()
                    .id_salt(("sheet_scroll", self.settings.sheet_generation))
                    .max_height(max_height)
                    .min_scrolled_height(min_height.min(max_height))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_min_height(min_height.min(max_height));
                    match sheet {
                        Sheet::AddWidget => self.add_widget_sheet(ui, pal),
                        Sheet::General => self.general_sheet(ui, pal),
                        Sheet::Sensors => self.sensors_sheet(ui, pal),
                        Sheet::Compare => self.compare_sheet(ui, pal),
                        Sheet::WhatsNew(update) => self.whats_new_sheet(ui, pal, update),
                    }
                });
                pressed
            });
        // Esc albo klik obok okna: edycja zostaje (bez utraty zmian), nowa karta nie jest dodawana.
        let pressed = modal.inner;
        let dismissed = pressed.is_none() && modal.should_close();
        if sheet == Sheet::WhatsNew(true) && (pressed.is_some() || dismissed) {
            self.config.last_version = crate::VERSION.to_owned();
            self.mark_dirty();
        }
        match (sheet, pressed) {
            (Sheet::AddWidget, Some(SheetButton::Confirm)) => {
                actions.push(WidgetAction::Add(self.settings.add_metric, self.settings.add_kind));
                self.settings.close_sheet();
            }
            (Sheet::Compare, Some(SheetButton::Confirm)) => self.open_comparison(),
            (Sheet::General, Some(SheetButton::Cancel)) => {
                if let Some(snapshot) = self.settings.general_snapshot.take()
                    && snapshot != self.config
                {
                    // apply_config ponownie rejestruje skroty, ustawia motyw i czestotliwosc odczytow.
                    self.apply_config(ctx, snapshot);
                    self.mark_dirty();
                }
                self.settings.close_sheet();
            }
            (_, Some(_)) => self.settings.close_sheet(),
            (_, None) if dismissed => self.settings.close_sheet(),
            _ => {}
        }
    }

    pub(super) fn widget_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette, id: u64, actions: &mut Vec<WidgetAction>) {
        let Some(index) = self.config.widgets.iter().position(|w| w.id == id) else {
            ui.label(tr("Ta karta już nie istnieje.", "This card no longer exists."));
            return;
        };
        let before = self.config.widgets[index].clone();
        let mut changed = false;
        let mut new_metric = None;
        let mut new_kind = before.kind;
        let mut apply_background_to_all = None;
        let mut refit_strip = false;
        let mut new_anchor = None;
        let screen = self.screen;
        {
            let w = &mut self.config.widgets[index];

            let kind_footer = match w.kind {
                WidgetKind::Graph => tr(
                    "Główna metryka jest największa i ma progi kolorów. Każdą dodatkową możesz pokazać na wykresie głównym (linia we własnej skali), na osobnym wykresie albo jako samą wartość.",
                    "The main metric is the largest and has color thresholds. Each extra one can be shown on the main graph (a line in its own scale), on a separate graph, or as a value only.",
                ),
                WidgetKind::Bar => tr(
                    "Główna metryka jest największa i ma progi kolorów. Dodatkowe pokazują się jako mniejsze paski pod głównym.",
                    "The main metric is the largest and has color thresholds. Extra metrics are shown as smaller bars below the main one.",
                ),
                WidgetKind::Gauge => tr(
                    "Główna metryka jest największa i ma progi kolorów. Dodatkowe pokazują się jako wewnętrzne pierścienie wskaźnika.",
                    "The main metric is the largest and has color thresholds. Extra metrics are shown as inner rings of the gauge.",
                ),
                WidgetKind::Number => tr(
                    "Główna metryka jest największa i ma progi kolorów. Dodatkowe pokazują się jako wartości z prawej.",
                    "The main metric is the largest and has color thresholds. Extra metrics are shown as values on the right.",
                ),
                WidgetKind::Fans => tr(
                    "Karta pokazuje obroty wszystkich wykrytych wentylatorów, pompy i temperaturę cieczy AIO. Poniżej wybierzesz, które pokazać.",
                    "The card shows the speed of all detected fans and pumps, and the AIO liquid temperature. Choose which ones to show below.",
                ),
                WidgetKind::Strip => tr(
                    "Wszystkie metryki w jednym wierszu, po kolei. W pasku możesz łączyć różne podzespoły (np. GPU i RAM). VRAM i RAM w GB pokazują się jako użyte / całość.",
                    "All metrics in a single line, one after another. A strip can mix components (e.g. GPU and RAM). VRAM and RAM in GB are shown as used / total.",
                ),
                WidgetKind::Status => tr(
                    "Zielone „Wszystko OK”, gdy temperatury, pamięć i płynność są w normie. Inaczej karta pokazuje najważniejszy problem, a pod nim następny albo to, co ogranicza FPS.",
                    "A green \"All good\" when temperatures, memory and smoothness are fine. Otherwise the card shows the most important problem, and below it the next one or what limits FPS.",
                ),
            };
            let shows_game = w.metric.device() == Device::Game || w.extra.iter().any(|e| e.metric.device() == Device::Game);
            let metrics_footer = if shows_game {
                format!("{kind_footer} {}", tr("FPS jest mierzony tylko w grach - w programie, którego okno zajmuje cały monitor (pełny ekran albo okno bez ramki). Przeglądarki i inne programy w zwykłych oknach są pomijane.", "FPS is measured in games only - a program whose window fills the whole monitor (fullscreen or borderless window). Browsers and other programs in regular windows are ignored."))
            } else {
                kind_footer.to_owned()
            };
            ui_kit::group(
                ui,
                pal,
                Some(tr("Metryki", "Metrics")),
                Some(&metrics_footer),
                |ui| {
                    ui_kit::row(ui, pal, tr("Główna", "Main"), |ui| {
                        egui::ComboBox::from_id_salt("metric").selected_text(w.metric.label()).show_ui(ui, |ui| {
                            for m in Metric::ALL {
                                if ui.selectable_label(m == w.metric, m.label()).clicked() && m != w.metric {
                                    new_metric = Some(m);
                                }
                            }
                        });
                    });
                    let is_graph = w.kind == WidgetKind::Graph;
                    let mut remove = None;
                    let mut set_chart = None;
                    for (i, extra) in w.extra.iter().enumerate() {
                        ui_kit::divider(ui, pal);
                        ui_kit::row(ui, pal, extra.metric.label(), |ui| {
                            let button = egui::Button::new(RichText::new(tr("Usuń", "Remove")).color(pal.destructive))
                                .fill(Color32::TRANSPARENT);
                            if ui.add(button).clicked() {
                                remove = Some(i);
                            }
                            // Kolorowa kropka = kolor linii/paska tej metryki na karcie.
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 5.0, widgets::metric_color(extra.metric));
                        });
                        if is_graph && !extra.metric.is_state() {
                            ui_kit::row(ui, pal, "", |ui| {
                                egui::ComboBox::from_id_salt(("extra_chart", i)).selected_text(extra.chart.label()).show_ui(ui, |ui| {
                                    for chart in ExtraChart::ALL {
                                        if ui.selectable_label(chart == extra.chart, chart.label()).clicked() && chart != extra.chart {
                                            set_chart = Some((i, chart));
                                        }
                                    }
                                });
                            });
                        }
                    }
                    if let Some(i) = remove {
                        w.remove_extra(i);
                        changed = true;
                    }
                    if let Some((i, chart)) = set_chart {
                        w.set_extra_chart(i, chart);
                        changed = true;
                    }
                    let available = w.available_extra();
                    if !available.is_empty() {
                        ui_kit::divider(ui, pal);
                        padded(ui, |ui| {
                            ui.menu_button(RichText::new(tr("+  Dodaj metrykę", "+  Add metric")).color(pal.accent), |ui| {
                                for metric in available {
                                    if is_graph && !metric.is_state() {
                                        // Na wykresie od razu pytamy, jak pokazac metryke.
                                        ui.menu_button(metric.label(), |ui| {
                                            for chart in ExtraChart::ALL {
                                                if ui.button(chart.label()).clicked() {
                                                    w.add_extra(metric, chart);
                                                    changed = true;
                                                    ui.close();
                                                }
                                            }
                                        });
                                    } else if ui.button(metric.label()).clicked() {
                                        w.add_extra(metric, ExtraChart::default());
                                        changed = true;
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                },
            );

            if w.kind == WidgetKind::Fans {
                let data = self.sensors.lock();
                let rows = widgets::fan_rows(&data, None);
                drop(data);
                ui_kit::group(
                    ui,
                    pal,
                    Some(tr("Wentylatory", "Fans")),
                    Some(tr(
                        "Wentylatory płyty wymagają PawnIO i uruchomienia jako administrator. AIO są czytane przez USB - program producenta (NZXT CAM, iCUE) może je blokować.",
                        "Motherboard fans require PawnIO and running as administrator. AIOs are read over USB - the vendor app (NZXT CAM, iCUE) may block them.",
                    )),
                    |ui| {
                        if rows.is_empty() {
                            padded(ui, |ui| {
                                ui.label(RichText::new(tr("Nie wykryto wentylatorów.", "No fans detected.")).color(pal.secondary));
                            });
                        }
                        for (i, row) in rows.iter().enumerate() {
                            if i > 0 {
                                ui_kit::divider(ui, pal);
                            }
                            let mut shown = !w.hidden_fans.contains(&row.id);
                            // Biezace obroty przy nazwie - latwiej rozpoznac, ktory kanal to pompa.
                            let rpm = row.rpm.map_or_else(|| "—".to_owned(), |rpm| format!("{rpm:.0} RPM"));
                            let mut label = w.fan_labels.get(&row.id).cloned().unwrap_or_default();
                            let mut renamed = false;
                            let toggled = ui_kit::row(ui, pal, &format!("{}  ·  {rpm}", row.name), |ui| {
                                ui_kit::toggle(ui, pal, &mut shown)
                            })
                            .changed();
                            ui_kit::row(ui, pal, tr("Własna nazwa", "Custom name"), |ui| {
                                renamed = ui
                                    .add(
                                        egui::TextEdit::singleline(&mut label)
                                            .id_salt(("fan_label", row.id.as_str()))
                                            .hint_text(row.name.as_str())
                                            .char_limit(32)
                                            .desired_width(150.0),
                                    )
                                    .changed();
                            });
                            if toggled {
                                if shown {
                                    w.hidden_fans.retain(|id| *id != row.id);
                                } else {
                                    w.hidden_fans.push(row.id.clone());
                                }
                                changed = true;
                            }
                            if renamed {
                                if label.trim().is_empty() {
                                    w.fan_labels.remove(&row.id);
                                } else {
                                    w.fan_labels.insert(row.id.clone(), label);
                                }
                                changed = true;
                            }
                        }
                    },
                );
            }

            let kinds = WidgetKind::for_metric(w.metric);
            if kinds.len() > 1 {
                ui_kit::group(ui, pal, Some(tr("Typ karty", "Card type")), None, |ui| {
                    padded(ui, |ui| {
                        let options: Vec<(WidgetKind, &str)> = kinds.iter().map(|k| (*k, k.label())).collect();
                        kind_picker(ui, pal, &mut new_kind, &options);
                    });
                });
            }

            let status = w.kind == WidgetKind::Status;
            ui_kit::group(ui, pal, Some(tr("Wygląd", "Appearance")), None, |ui| {
                // Karta "Status" sama dobiera znak, tekst i kolor.
                if !status {
                    ui_kit::row(ui, pal, tr("Ikona", "Icon"), |ui| {
                        egui::ComboBox::from_id_salt("icon").selected_text(w.icon.label()).show_ui(ui, |ui| {
                            for icon in WidgetIcon::ALL {
                                changed |= ui.selectable_value(&mut w.icon, icon, icon.label()).changed();
                            }
                        });
                    });
                    if !matches!(w.kind, WidgetKind::Fans | WidgetKind::Strip) {
                        ui_kit::divider(ui, pal);
                        ui_kit::row(ui, pal, tr("Stopka", "Footer"), |ui| {
                            egui::ComboBox::from_id_salt("footer").selected_text(w.footer.label()).show_ui(ui, |ui| {
                                for footer in WidgetFooter::ALL.into_iter().filter(|f| f.fits(w.metric)) {
                                    changed |= ui.selectable_value(&mut w.footer, footer, footer.label()).changed();
                                }
                            });
                        });
                    }
                    ui_kit::divider(ui, pal);
                    changed |= ui_kit::row(ui, pal, tr("Pokaż tytuł", "Show title"), |ui| ui_kit::toggle(ui, pal, &mut w.show_title)).changed();
                    if w.show_title {
                        ui_kit::divider(ui, pal);
                        ui_kit::row(ui, pal, tr("Tytuł", "Title"), |ui| {
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut w.title)
                                        .hint_text(w.metric.short_label())
                                        .char_limit(config::MAX_TITLE_CHARS)
                                        .desired_width(180.0),
                                )
                                .changed();
                        });
                    }
                    ui_kit::divider(ui, pal);
                    ui_kit::row(ui, pal, tr("Kolor akcentu", "Accent color"), |ui| {
                        if ui.small_button(tr("Domyślny", "Default")).clicked() {
                            w.accent = default_accent(w.metric);
                            changed = true;
                        }
                    });
                    changed |= ui_kit::color_swatches(ui, pal, &mut w.accent);
                    ui_kit::divider(ui, pal);
                }
                ui_kit::row(ui, pal, tr("Tło karty", "Card background"), |ui| {
                    changed |= ui
                        .add(egui::Slider::new(&mut w.background_opacity, 0.0..=1.0).show_value(false))
                        .changed();
                });
                ui_kit::divider(ui, pal);
                ui_kit::row(ui, pal, tr("Kolor tła", "Background color"), |ui| {
                    if ui.small_button(tr("Wszystkim kartom", "All cards"))
                        .on_hover_text(tr("Ustaw ten kolor i krycie tła na wszystkich kartach", "Apply this background color and opacity to all cards")).clicked() {
                        apply_background_to_all = Some((w.background_color, w.background_opacity));
                    }
                    if ui.small_button(tr("Domyślny", "Default")).clicked() {
                        w.background_color = config::DEFAULT_CARD_BACKGROUND;
                        changed = true;
                    }
                });
                changed |= ui_kit::color_swatches_from(ui, pal, &mut w.background_color, &ui_kit::BACKGROUND_PRESETS);
            });

            if w.kind == WidgetKind::Strip {
                if std::mem::take(&mut self.settings.scroll_to_strip_section) {
                    ui.scroll_to_cursor(Some(egui::Align::TOP));
                }
                ui_kit::group(
                    ui,
                    pal,
                    Some(tr("Pasek kompaktowy", "Compact strip")),
                    Some(tr(
                        "Wysokość paska wynika z czcionki (zmienisz ją też, ciągnąc róg paska w podglądzie). Szerokość dopasowuje się po zmianie zawartości - przycisk robi to na żądanie, z zapasem na największe wartości.",
                        "The strip height follows the font size (you can also drag the strip's corner in the preview). The width is fitted when the content changes - the button does it on demand, with room for the largest values.",
                    )),
                    |ui| {
                        ui_kit::row(ui, pal, tr("Rozmiar czcionki", "Font size"), |ui| {
                            let mut font = w.strip.font_size;
                            let (min, max) = config::STRIP_FONT_RANGE;
                            if ui.add(egui::Slider::new(&mut font, min..=max).step_by(1.0).suffix(" pt")).changed() {
                                w.set_strip_font(font);
                                changed = true;
                            }
                        });
                        ui_kit::divider(ui, pal);
                        changed |= ui_kit::row(ui, pal, tr("Etykiety dodatkowych metryk", "Extra metric labels"), |ui| {
                            ui_kit::toggle(ui, pal, &mut w.strip.show_labels)
                        })
                        .changed();
                        ui_kit::divider(ui, pal);
                        changed |= ui_kit::row(ui, pal, tr("Min i max głównej metryki", "Main metric min and max"), |ui| {
                            ui_kit::toggle(ui, pal, &mut w.strip.show_min_max)
                        })
                        .changed();
                        ui_kit::divider(ui, pal);
                        changed |= ui_kit::row(ui, pal, tr("Kreski między wartościami", "Separators between values"), |ui| {
                            ui_kit::toggle(ui, pal, &mut w.strip.separators)
                        })
                        .changed();
                        ui_kit::divider(ui, pal);
                        changed |= ui_kit::row(ui, pal, tr("Mini-wykres na końcu", "Mini graph at the end"), |ui| {
                            ui_kit::toggle(ui, pal, &mut w.strip.sparkline)
                        })
                        .changed();
                        ui_kit::divider(ui, pal);
                        if ui_kit::action_row(ui, pal, tr("Dopasuj szerokość", "Fit width"), pal.accent).clicked() {
                            refit_strip = true;
                        }
                    },
                );
            }

            let unit = w.metric.unit();
            let (min, max) = w.metric.range();
            // Prog powyzej zakresu (`IGNORE_LOAD`) wylacza kolor - pole nie moze go po cichu obnizyc.
            let max = max.max(w.warn_threshold).max(w.crit_threshold);
            // Progi dotycza tylko metryki glownej - nazwa metryki w naglowku, zeby bylo jasne czego.
            let thresholds_header = format!("{} {}", tr("Progi kolorów:", "Color thresholds:"), w.metric.label());
            if w.metric.has_thresholds() {
                let thresholds_footer = format!(
                    "{} {} {} {}",
                    tr("Gdy", "When"),
                    lowercase_first(w.metric.label()),
                    if w.metric.higher_is_worse() {
                        tr("przekroczy wartość", "exceeds")
                    } else {
                        tr("spadnie poniżej", "drops below")
                    },
                    tr(
                        "progu ostrzeżenia, liczba na karcie robi się żółta, a po progu krytycznym czerwona. Dodatkowe metryki mają stałe progi.",
                        "the warning threshold, the number on the card turns yellow, and past the critical threshold red. Extra metrics have fixed thresholds.",
                    ),
                );
                let (warn_label, crit_label) = if w.metric.higher_is_worse() {
                    (tr("Ostrzeżenie (żółty) od", "Warning (yellow) from"), tr("Krytyczny (czerwony) od", "Critical (red) from"))
                } else {
                    (tr("Ostrzeżenie (żółty) poniżej", "Warning (yellow) below"), tr("Krytyczny (czerwony) poniżej", "Critical (red) below"))
                };
                ui_kit::group(ui, pal, Some(&thresholds_header), Some(&thresholds_footer), |ui| {
                    ui_kit::row(ui, pal, warn_label, |ui| {
                        changed |= ui
                            .add(egui::DragValue::new(&mut w.warn_threshold).range(min..=max).speed(0.5).suffix(unit))
                            .changed();
                    });
                    ui_kit::divider(ui, pal);
                    ui_kit::row(ui, pal, crit_label, |ui| {
                        changed |= ui
                            .add(egui::DragValue::new(&mut w.crit_threshold).range(min..=max).speed(0.5).suffix(unit))
                            .changed();
                    });
                });
            } else if !status {
                // Zegary i napiecia nie maja progow - wysoka wartosc to normalna praca, nie ostrzezenie.
                ui_kit::group(ui, pal, Some(&thresholds_header), None, |ui| {
                    padded(ui, |ui| {
                        ui.label(
                            RichText::new(tr(
                                "Ta metryka nie zmienia koloru - wysoka wartość to normalna praca, nie ostrzeżenie.",
                                "This metric doesn't change color - a high value is normal operation, not a warning.",
                            ))
                                .color(pal.secondary),
                        );
                    });
                });
            }
            // Krytyczny prog musi lezec "dalej" niz ostrzezenie (wyzej dla temperatur, nizej dla FPS).
            if w.metric.higher_is_worse() {
                w.crit_threshold = w.crit_threshold.max(w.warn_threshold);
            } else {
                w.crit_threshold = w.crit_threshold.min(w.warn_threshold);
            }

            ui_kit::group(
                ui,
                pal,
                Some(tr("Położenie", "Placement")),
                Some(tr("Przypiętej karty nie da się osobno przesunąć ani zmienić jej rozmiaru. Przenosi się tylko razem z grupą.", "A pinned card can't be moved or resized by itself. It only moves together with its group.")),
                |ui| {
                    changed |= ui_kit::row(ui, pal, tr("Przypięta", "Pinned"), |ui| ui_kit::toggle(ui, pal, &mut w.pinned)).changed();
                    ui_kit::divider(ui, pal);
                    let enabled = !w.pinned;
                    padded(ui, |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            let mut anchor = w.anchor;
                            if anchor_picker(ui, pal, &mut anchor, true) {
                                new_anchor = Some(anchor);
                            }
                        });
                    });
                    ui_kit::divider(ui, pal);
                    if w.anchor == Anchor::Free {
                        ui_kit::row(ui, pal, tr("Pozycja", "Position"), |ui| {
                            ui.add_enabled_ui(enabled, |ui| {
                                changed |= ui.add(egui::DragValue::new(&mut w.pos[1]).prefix("Y ")).changed();
                                changed |= ui.add(egui::DragValue::new(&mut w.pos[0]).prefix("X ")).changed();
                            });
                        });
                        ui_kit::divider(ui, pal);
                    }
                    let min_size = w.kind.min_size();
                    ui_kit::row(ui, pal, tr("Rozmiar", "Size"), |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            // Wysokosc paska kompaktowego wynika z czcionki - bez recznej zmiany.
                            if w.kind != WidgetKind::Strip {
                                changed |= ui
                                    .add(egui::DragValue::new(&mut w.size[1]).prefix("H ").range(min_size[1]..=2000.0))
                                    .changed();
                            }
                            changed |= ui
                                .add(egui::DragValue::new(&mut w.size[0]).prefix("W ").range(min_size[0]..=2000.0))
                                .changed();
                        });
                    });
                },
            );
            if changed {
                let rect = clamp_to_screen(Rect::from_min_size(w.pos.into(), w.size.into()), screen);
                w.pos = rect.min.into();
            }
        }

        ui_kit::group(ui, pal, None, None, |ui| {
            if ui_kit::action_row(ui, pal, tr("Duplikuj kartę", "Duplicate card"), pal.accent).clicked() {
                actions.push(WidgetAction::Duplicate(id));
            }
            // W grupie kolejnosc na liscie to kolejnosc kart, a nie warstwa.
            if before.anchor == Anchor::Free {
                ui_kit::divider(ui, pal);
                if ui_kit::action_row(ui, pal, tr("Przenieś na wierzch", "Bring to front"), pal.accent).clicked() {
                    actions.push(WidgetAction::BringToFront(id));
                }
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Usuń kartę", "Delete card"), pal.destructive).clicked() {
                actions.push(WidgetAction::Delete(id));
            }
        });

        if let Some(m) = new_metric {
            actions.push(WidgetAction::SetMetric(id, m));
        }
        if let Some((color, opacity)) = apply_background_to_all {
            for widget in &mut self.config.widgets {
                widget.background_color = color;
                widget.background_opacity = opacity;
            }
            changed = true;
        }
        if new_kind != before.kind {
            actions.push(WidgetAction::SetKind(id, new_kind));
        }
        // Pasek kompaktowy rosnie/maleje razem z zawartoscia (jak karty z dodatkowymi wierszami).
        if refit_strip || strip_content_key(&before) != strip_content_key(&self.config.widgets[index]) {
            self.fit_strip(ui.ctx(), id);
        }
        if let Some(anchor) = new_anchor {
            // Dolacza na koniec grupy (cel daleko poza ekranem); karta dowolna zostaje tam, gdzie stoi.
            if anchor == Anchor::Free {
                self.config.widgets[index].anchor = Anchor::Free;
            } else {
                groups::place_in_group(&mut self.config, id, anchor, self.screen.max + self.screen.size() * 10.0, self.screen);
            }
            changed = true;
        }
        if changed {
            self.mark_dirty();
        }
    }

    fn add_widget_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let mut sample = config::suggested_widget(0, self.settings.add_metric, self.settings.add_kind, [0.0, 0.0]);
        sample.id = u64::MAX;
        let stage = ui_kit::preview_stage(ui, preview_stage_height(ui.available_width(), &sample));
        self.paint_preview(ui, stage, &sample);

        let kinds = WidgetKind::for_metric(self.settings.add_metric);
        if !kinds.contains(&self.settings.add_kind) {
            self.settings.add_kind = kinds[0];
        }
        if kinds.len() > 1 {
            ui_kit::group(ui, pal, Some(tr("Typ karty", "Card type")), None, |ui| {
                padded(ui, |ui| {
                    let options: Vec<(WidgetKind, &str)> = kinds.iter().map(|k| (*k, k.label())).collect();
                    kind_picker(ui, pal, &mut self.settings.add_kind, &options);
                });
            });
        }
        ui_kit::group(ui, pal, Some(tr("Co pokazać", "What to show")), None, |ui| {
            for (i, metric) in Metric::ALL.into_iter().enumerate() {
                if i > 0 {
                    ui_kit::divider(ui, pal);
                }
                let [r, g, b] = config::default_accent(metric);
                let selected = self.settings.add_metric == metric;
                let (color, icon) = (Color32::from_rgb(r, g, b), default_icon(metric));
                let leading = if icon == WidgetIcon::None { Leading::Glyph(color, crate::icons::CHECK) } else { Leading::Icon(color, icon) };
                let response = ui_kit::nav_row(
                    ui,
                    pal,
                    leading,
                    metric.label(),
                    &if selected { crate::icons::CHECK.to_string() } else { String::new() },
                    selected,
                );
                if response.clicked() {
                    self.settings.add_metric = metric;
                }
            }
        });
    }

    fn general_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let ctx = ui.ctx().clone();
        if self.settings.general_snapshot.is_none() {
            self.settings.general_snapshot = Some(self.config.clone());
        }
        let mut changed = false;
        let mut timing = false;

        self.hotkey_group(ui, pal, HotkeySlot::Overlay);
        self.hotkey_group(ui, pal, HotkeySlot::Settings);
        self.hotkey_group(ui, pal, HotkeySlot::Layout);
        ui_kit::group(
            ui,
            pal,
            Some(tr("Co przełączać", "What to switch")),
            Some(tr(
                "Skrót zaczyna od układu gry (poza grą od twojego), potem włącza zaznaczone układy i wraca na początek. Wykrywanie działa też bez skrótu.",
                "The shortcut starts with the game's layout (or yours outside games), then turns on the checked setups and starts over. Detection works without the shortcut too.",
            )),
            |ui| {
                changed |= ui_kit::row(ui, pal, tr("Wykrywaj grę i włączaj jej układ", "Detect the game and use its layout"), |ui| {
                    ui_kit::toggle(ui, pal, &mut self.config.game_layouts)
                })
                .changed();
                for preset in LayoutPreset::all() {
                    ui_kit::divider(ui, pal);
                    let mut on = self.config.layout_cycle.iter().any(|key| key == preset.key());
                    if ui_kit::row(ui, pal, preset.label(), |ui| ui_kit::toggle(ui, pal, &mut on)).changed() {
                        self.config.layout_cycle.retain(|key| key != preset.key());
                        if on {
                            self.config.layout_cycle.push(preset.key().to_owned());
                        }
                        changed = true;
                    }
                }
            },
        );
        self.hotkey_group(ui, pal, HotkeySlot::Recording);

        ui_kit::group(
            ui,
            pal,
            Some(tr("Długość nagrania", "Recording length")),
            Some(tr(
                "Po tym czasie nagranie samo się kończy - wygodne do porównywania ustawień. „Bez limitu” nagrywa do ponownego skrótu albo zamknięcia gry.",
                "Recording stops by itself after this time - handy for comparing settings. \"No limit\" records until you press the shortcut again or close the game.",
            )),
            |ui| {
                padded(ui, |ui| {
                    let options = [(0, tr("Bez limitu", "No limit")), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min")];
                    changed |= ui_kit::segmented(ui, pal, &mut self.config.record_seconds, &options);
                });
            },
        );

        ui_kit::group(ui, pal, Some("Overlay"), None, |ui| {
            ui_kit::row(ui, pal, tr("Krycie", "Opacity"), |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.overlay_opacity, 0.1..=1.0).show_value(false))
                    .changed();
            });
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Powiększenie tekstu", "Text size boost"), |ui| {
                // Karty rosna razem z tekstem (o miejsce zajete przez napisy), wykresy zostaja.
                let mut boost = self.config.font_boost;
                if ui
                    .add(egui::Slider::new(&mut boost, 0..=config::MAX_FONT_BOOST).prefix("+").suffix(" pt"))
                    .changed()
                {
                    self.config.set_font_boost(boost);
                    changed = true;
                }
            });
            ui_kit::divider(ui, pal);
            changed |= ui_kit::row(ui, pal, tr("Płynne animacje", "Smooth animations"), |ui| ui_kit::toggle(ui, pal, &mut self.config.animations)).changed();
        });

        ui_kit::group(ui, pal, Some(tr("Dane", "Data")), None, |ui| {
            ui_kit::row(ui, pal, tr("Odświeżanie", "Refresh interval"), |ui| {
                timing |= ui
                    .add(egui::Slider::new(&mut self.config.sample_interval_ms, 250..=5000).suffix(" ms").step_by(50.0))
                    .changed();
            });
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Historia wykresu", "Graph history"), |ui| {
                timing |= ui.add(egui::Slider::new(&mut self.config.history_seconds, 10..=600).suffix(" s")).changed();
            });
        });

        let (disks, adapters) = {
            let data = self.sensors.lock();
            (data.disks.clone(), data.net_adapters.clone())
        };
        ui_kit::group(
            ui,
            pal,
            Some(tr("Dysk i sieć", "Disk & network")),
            Some(tr(
                "Z którego dysku i karty sieciowej pochodzą metryki dysku i sieci. „Wszystkie” sumuje transfer; sieć liczy tylko karty fizyczne, bez wirtualnych (VPN, Hyper-V, WSL).",
                "Which disk and network adapter the disk and network metrics come from. \"All\" sums the transfer; network counts physical adapters only, without virtual ones (VPN, Hyper-V, WSL).",
            )),
            |ui| {
                ui_kit::row(ui, pal, tr("Dysk", "Disk"), |ui| {
                    timing |= device_combo(ui, "disk_device", &mut self.config.disk, &disks);
                });
                ui_kit::divider(ui, pal);
                ui_kit::row(ui, pal, tr("Karta sieciowa", "Network adapter"), |ui| {
                    timing |= device_combo(ui, "network_adapter", &mut self.config.network_adapter, &adapters);
                });
            },
        );

        ui_kit::group(
            ui,
            pal,
            Some(tr("Pomiar FPS", "FPS measurement")),
            Some(tr(
                "FPS jest mierzony tylko w grach - w programie, którego okno zajmuje cały monitor (pełny ekran albo okno bez ramki). Przeglądarki i inne programy w zwykłych oknach są pomijane. Średni FPS oraz 1% i 0.1% low są liczone z ostatnich N sekund gry. Krótsze okno szybciej reaguje na zacięcia i ich koniec, dłuższe daje stabilniejszy wynik (jak w benchmarkach).",
                "FPS is measured in games only - a program whose window fills the whole monitor (fullscreen or borderless window). Browsers and other programs in regular windows are ignored. Average FPS and 1% / 0.1% lows are calculated from the last N seconds of gameplay. A shorter window reacts faster to stutters and their end, a longer one gives a steadier result (like in benchmarks).",
            )),
            |ui| {
                ui_kit::row(ui, pal, tr("Okno średniej i lows", "Average & lows window"), |ui| {
                    timing |= ui
                        .add(egui::Slider::new(&mut self.config.fps_stats_seconds, 2..=120).suffix(" s"))
                        .changed();
                });
            },
        );

        ui_kit::group(
            ui,
            pal,
            Some(tr("Generator klatek", "Frame generation")),
            Some(tr(
                "Włącz, gdy gra używa DLSS albo FSR Frame Generation. Klatki przychodzą wtedy parami (długa i bardzo krótka), co zaniża 1% i 0.1% low. Program rozpoznaje takie pary i dzieli ich czas po równo, a raport z nagrania pokazuje też FPS bez generatora. Raport bierze ustawienie z chwili startu nagrania.",
                "Turn on when the game uses DLSS or FSR Frame Generation. Frames then arrive in pairs (a long one and a very short one), which lowers the 1% and 0.1% lows. The program recognizes such pairs and splits their time evenly, and session reports also show FPS without generated frames. A report uses the setting from when the recording started.",
            )),
            |ui| {
                timing |= ui_kit::row(ui, pal, tr("Uwzględniaj generator klatek", "Account for frame generation"), |ui| {
                    ui_kit::toggle(ui, pal, &mut self.config.frame_generation)
                })
                .changed();
            },
        );

        ui_kit::group(ui, pal, Some(tr("Układanie kart", "Card layout")), None, |ui| {
            ui_kit::row(ui, pal, tr("Rozmiar siatki", "Grid size"), |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.grid_size, 2.0..=64.0).suffix(" pt").step_by(1.0))
                    .changed();
            });
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Zasięg przyciągania", "Snap distance"), |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.snap_distance, 0.0..=64.0).suffix(" pt").step_by(1.0))
                    .changed();
            });
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Odstęp grup od krawędzi", "Group margin"), |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.group_margin, 0.0..=200.0).suffix(" pt").step_by(1.0))
                    .changed();
            });
        });

        self.autostart_group(ui, pal);

        let footer = tr(
            "Raz na dobę program pyta GitHuba o numer najnowszej wersji i pokazuje link na górze panelu. Niczego sam nie pobiera ani nie instaluje i nie wysyła danych o komputerze.",
            "Once a day the program asks GitHub for the latest version number and shows a link at the top of the panel. It never downloads or installs anything by itself and sends no data about your computer.",
        );
        ui_kit::group(ui, pal, Some(tr("Nowe wersje", "New versions")), Some(footer), |ui| {
            changed |= ui_kit::row(ui, pal, tr("Sprawdzaj nowe wersje", "Check for new versions"), |ui| {
                ui_kit::toggle(ui, pal, &mut self.config.check_updates)
            })
            .changed();
            ui_kit::divider(ui, pal);
            let text = match self.updates.state() {
                State::Unknown => tr("Sprawdź teraz", "Check now").to_owned(),
                State::Checking => tr("Sprawdzam…", "Checking…").to_owned(),
                State::UpToDate => tr("Masz najnowszą wersję", "You have the latest version").to_owned(),
                State::Newer(version) => format!("{} {version}", tr("Jest nowa wersja", "New version")),
                State::Failed => tr("Nie udało się połączyć - spróbuj ponownie", "Couldn't connect - try again").to_owned(),
            };
            if ui_kit::action_row(ui, pal, &text, pal.accent).clicked() {
                match self.updates.state() {
                    State::Newer(version) => {
                        if let Err(err) = recording::open(version.url().as_ref()) {
                            self.status = Some((err.to_string(), true));
                        }
                    }
                    _ => self.check_for_updates(&ctx),
                }
            }
        });

        let mut theme = self.config.panel_theme;
        ui_kit::group(ui, pal, Some(tr("Okno konfiguracji", "Settings window")), None, |ui| {
            changed |= ui_kit::row(ui, pal, tr("Otwieraj przy starcie", "Open on startup"), |ui| {
                ui_kit::toggle(ui, pal, &mut self.config.show_settings_on_start)
            })
            .changed();
            ui_kit::divider(ui, pal);
            padded(ui, |ui| {
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut theme,
                    &[(PanelTheme::Dark, tr("Ciemny", "Dark")), (PanelTheme::Light, tr("Jasny", "Light"))],
                );
            });
        });

        // Jezyk: naglowek w obu jezykach, zeby dalo sie go znalezc po pomylkowej zmianie.
        let mut language = self.config.language;
        ui_kit::group(ui, pal, Some("Język / Language"), None, |ui| {
            padded(ui, |ui| {
                let options: Vec<(LanguageSetting, &str)> = LanguageSetting::ALL.iter().map(|l| (*l, l.label())).collect();
                ui_kit::segmented(ui, pal, &mut language, &options);
            });
        });
        if language != self.config.language {
            self.config.language = language;
            self.config.apply_language();
            changed = true;
        }

        if theme != self.config.panel_theme {
            self.set_panel_theme(&ctx, theme);
        }
        if timing {
            self.timing_changed();
        }
        if changed {
            self.mark_dirty();
        }
    }

    /// Autostart z Windows jako administrator (zadanie w Harmonogramie, patrz `autostart`).
    /// Stan jest odczytywany i zmieniany w tle - zmiana bez admina czeka na zgode UAC.
    fn autostart_group(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let state = &mut self.settings;
        if let Some(result) = state.autostart_job.as_ref().and_then(autostart::Job::poll) {
            state.autostart_job = None;
            if let Err(err) = &result {
                self.status = Some((err.clone(), true));
            }
            state.autostart = Some(result);
        }
        let mut change = None;
        if state.autostart.is_none() && state.autostart_job.is_none() {
            change = Some(None);
        }
        let busy = state.autostart_job.is_some();
        let current = state.autostart.as_ref().and_then(|r| r.as_ref().ok()).cloned();
        let footer = if autostart::is_elevated() {
            tr(
                "Program startuje po zalogowaniu z uprawnieniami administratora, bez pytania UAC - działają wtedy FPS, temperatura CPU i wentylatory płyty.",
                "The program starts at logon with administrator rights, without a UAC prompt - FPS, CPU temperature and motherboard fans then work.",
            )
        } else {
            tr(
                "Program startuje po zalogowaniu z uprawnieniami administratora, bez pytania UAC - działają wtedy FPS, temperatura CPU i wentylatory płyty. Program działa teraz bez uprawnień administratora, więc zmiana poprosi raz o zgodę (UAC).",
                "The program starts at logon with administrator rights, without a UAC prompt - FPS, CPU temperature and motherboard fans then work. The program is running without administrator rights now, so the change asks for approval (UAC) once.",
            )
        };
        ui_kit::group(ui, pal, Some(tr("Uruchamianie", "Startup")), Some(footer), |ui| {
            ui_kit::row(ui, pal, tr("Uruchamiaj z Windows jako administrator", "Start with Windows as administrator"), |ui| {
                if busy || current.is_none() {
                    ui.spinner();
                    return;
                }
                let mut on = current != Some(autostart::Status::Off);
                if ui_kit::toggle(ui, pal, &mut on).changed() {
                    change = Some(Some(on));
                }
            });
            if let Some(autostart::Status::OtherPath(path)) = &current {
                ui_kit::divider(ui, pal);
                ui_kit::row(ui, pal, tr("Zadanie uruchamia inny plik", "The task starts another file"), |ui| {
                    ui.add(egui::Label::new(RichText::new(path).size(11.5).color(pal.secondary)).truncate())
                        .on_hover_text(path.as_str());
                });
                ui_kit::divider(ui, pal);
                if !busy
                    && ui_kit::action_row(ui, pal, tr("Ustaw na ten plik programu", "Point it to this program file"), pal.accent).clicked()
                {
                    change = Some(Some(true));
                }
            }
        });
        if let Some(change) = change {
            let ctx = ui.ctx().clone();
            self.settings.autostart_job = Some(autostart::Job::spawn(change, move || ctx.request_repaint()));
        }
    }

    /// Sekcja jednego skrotu: aktualne klocki, nagrywanie i ukladanie z klockow.
    fn hotkey_group(&mut self, ui: &mut egui::Ui, pal: &Palette, slot: HotkeySlot) {
        let (title, footer) = match slot {
            HotkeySlot::Overlay => (
                tr("Pokaż / ukryj overlay w grze", "Show / hide overlay in game"),
                tr("Działa także w grze. Musi zawierać Ctrl, Alt lub Shift.", "Works in game too. Must include Ctrl, Alt or Shift."),
            ),
            HotkeySlot::Settings => (
                tr("Okno konfiguracji", "Settings window"),
                tr("Otwiera i zamyka to okno. Musi zawierać Ctrl, Alt lub Shift.", "Opens and closes this window. Must include Ctrl, Alt or Shift."),
            ),
            HotkeySlot::Recording => (
                tr("Nagrywanie sesji", "Session recording"),
                tr("Zaczyna i kończy nagrywanie, działa w grze. Musi zawierać Ctrl, Alt lub Shift.", "Starts and stops recording, works in game. Must include Ctrl, Alt or Shift."),
            ),
            HotkeySlot::Layout => (
                tr("Przełączanie układów w grze", "Switch layouts in game"),
                tr("Każde naciśnięcie włącza następny układ i na chwilę pokazuje jego nazwę. Musi zawierać Ctrl, Alt lub Shift.", "Each press turns on the next layout and briefly shows its name. Must include Ctrl, Alt or Shift."),
            ),
        };
        let current = slot.text(&self.config).to_owned();
        let index = slot.index();
        let draft = &mut self.settings.hotkey_drafts[index];
        if draft.is_none() {
            *draft = Some(split_hotkey(&current));
        }
        let mut apply = None;

        ui_kit::group(ui, pal, Some(title), Some(footer), |ui| {
            ui_kit::row(ui, pal, tr("Aktualny skrót", "Current shortcut"), |ui| {
                if current.is_empty() {
                    ui.label(RichText::new(tr("Nie ustawiono", "Not set")).color(pal.secondary));
                    return;
                }
                if slot == HotkeySlot::Layout && ui.small_button(tr("Wyłącz", "Turn off")).clicked() {
                    apply = Some(String::new());
                }
                keycaps(ui, pal, &hotkey_parts(&current));
            });
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Nagraj z klawiatury", "Record from keyboard"), |ui| {
                let recording = self.settings.recording_hotkey == Some(slot);
                let text = if recording {
                    RichText::new(tr("Naciśnij skrót…  (Esc = anuluj)", "Press a shortcut…  (Esc = cancel)")).color(pal.accent)
                } else {
                    RichText::new(tr("Nagraj", "Record")).color(pal.accent)
                };
                if ui.button(text).clicked() {
                    self.settings.recording_hotkey = if recording { None } else { Some(slot) };
                }
            });
            ui_kit::divider(ui, pal);
            padded(ui, |ui| {
                ui.label(RichText::new(tr("Ułóż z klocków", "Build from keys")).color(pal.label));
                ui.add_space(6.0);
                let Some((modifiers, key)) = &mut self.settings.hotkey_drafts[index] else { return };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    keycap_toggle(ui, pal, "Ctrl", &mut modifiers.ctrl);
                    keycap_toggle(ui, pal, "Alt", &mut modifiers.alt);
                    keycap_toggle(ui, pal, "Shift", &mut modifiers.shift);
                    ui.label(RichText::new("+").size(16.0).color(pal.secondary));
                    let selected = key.map(|k| k.symbol_or_name().to_owned()).unwrap_or_else(|| tr("Klawisz", "Key").to_owned());
                    egui::ComboBox::from_id_salt(("hotkey_key", index))
                        .selected_text(selected)
                        .height(320.0)
                        .show_ui(ui, |ui| {
                            for candidate in selectable_keys() {
                                ui.selectable_value(key, Some(candidate), candidate.symbol_or_name());
                            }
                        });
                });
                ui.add_space(8.0);
                let built = key.and_then(|k| hotkey_string(*modifiers, k));
                ui.horizontal(|ui| {
                    match &built {
                        Some(text) => keycaps(ui, pal, &hotkey_parts(text)),
                        None => {
                            ui.label(RichText::new(tr("Wybierz co najmniej jeden z Ctrl/Alt/Shift i klawisz", "Pick at least one of Ctrl/Alt/Shift and a key")).color(pal.secondary));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_apply = built.as_ref().is_some_and(|text| *text != current);
                        if ui.add_enabled(can_apply, egui::Button::new(tr("Ustaw skrót", "Set shortcut"))).clicked() {
                            apply = built.clone();
                        }
                    });
                });
            });
        });

        if let Some(text) = apply {
            self.apply_hotkey(slot, text);
        }
    }

    fn apply_hotkey(&mut self, slot: HotkeySlot, text: String) {
        match self.hotkeys.set(slot, &text) {
            Ok(()) => {
                let message = if text.is_empty() {
                    tr("Skrót wyłączony", "Shortcut turned off").to_owned()
                } else {
                    format!("{} {}", tr("Nowy skrót:", "New shortcut:"), hotkey_parts(&text).join(" + "))
                };
                self.status = Some((message, false));
                self.settings.hotkey_drafts[slot.index()] = Some(split_hotkey(&text));
                *slot.text_mut(&mut self.config) = text;
                self.mark_dirty();
            }
            Err(err) => self.status = Some((err, true)),
        }
    }

    fn whats_new_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette, update: bool) {
        let releases = if update { whats_new::since(&self.config.last_version) } else { whats_new::all() };
        for release in releases {
            let title = format!("ArtVitals {}", release.version);
            ui_kit::group(ui, pal, Some(&title), None, |ui| {
                for (i, change) in release.changes().enumerate() {
                    if i > 0 {
                        ui_kit::divider(ui, pal);
                    }
                    padded(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(change).color(pal.label)).wrap());
                    });
                }
            });
        }
    }

    fn compare_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let (entries, pair) = &mut self.settings.compare;
        let Some((before, after)) = pair else {
            ui_kit::group(ui, pal, None, None, |ui| {
                padded(ui, |ui| {
                    ui.label(RichText::new(tr(
                        "Potrzebne są dwa nagrania. Nagraj ten sam fragment gry przed zmianą ustawień i po niej.",
                        "Two recordings are needed. Record the same part of a game before and after changing settings.",
                    )).color(pal.secondary));
                });
            });
            return;
        };
        let footer = tr(
            "Porównanie otworzy się w przeglądarce i zapisze w folderze nagrań. Wynik ma sens, gdy oba nagrania pokazują ten sam fragment gry i trwają podobnie długo - stały czas ustawisz w Ogólnych, w „Długość nagrania”.",
            "The comparison opens in the browser and is saved in the recordings folder. The result is meaningful when both recordings show the same part of a game and last about as long - set a fixed time in General, under \"Recording length\".",
        );
        ui_kit::group(ui, pal, Some(tr("Które nagrania", "Which recordings")), Some(footer), |ui| {
            for (salt, title, chosen) in [("before", tr("Przed zmianą", "Before"), before), ("after", tr("Po zmianie", "After"), after)] {
                if salt == "after" {
                    ui_kit::divider(ui, pal);
                }
                ui_kit::row(ui, pal, title, |ui| {
                    egui::ComboBox::from_id_salt(("compare", salt))
                        .width(330.0)
                        .height(360.0)
                        .truncate()
                        .selected_text(entries[*chosen].label())
                        .show_ui(ui, |ui| {
                            for (i, entry) in entries.iter().enumerate() {
                                ui.selectable_value(chosen, i, entry.label());
                            }
                        });
                });
            }
        });
    }

    fn open_comparison(&mut self) {
        let (entries, pair) = &self.settings.compare;
        let Some((before, after)) = *pair else {
            self.settings.close_sheet();
            return;
        };
        if before == after {
            self.status = Some((tr("Wybierz dwa różne nagrania", "Pick two different recordings").to_owned(), true));
            return;
        }
        let result = compare::save(&entries[before], &entries[after], &recording::folder())
            .and_then(|path| recording::open(&path).map_err(|err| err.to_string()));
        match result {
            Ok(()) => self.settings.close_sheet(),
            Err(err) => {
                log::error!("Porownanie nagran: {err}");
                self.status = Some((format!("{} {err}", tr("Nie udało się porównać nagrań:", "Couldn't compare the recordings:")), true));
            }
        }
    }

    fn sensors_sheet(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let data = self.sensors.lock();
        let footer = format!(
            "{}{}",
            data.gpu_name.as_deref().unwrap_or(tr("Brak karty NVIDIA", "No NVIDIA card")),
            match &data.fps_process {
                Some(process) => format!(
                    "  ·  {} {process} ({} {} s)",
                    tr("FPS mierzone dla:", "FPS measured for:"),
                    tr("średnia i lows z ostatnich", "average and lows from the last"),
                    self.config.fps_stats_seconds
                ),
                None => format!(
                    "  ·  {}",
                    tr(
                        "FPS: brak gry - mierzony tylko w programie na pełnym ekranie albo w oknie bez ramki",
                        "FPS: no game - measured only in a program running fullscreen or in a borderless window",
                    )
                ),
            }
        );
        ui_kit::group(ui, pal, Some(tr("Odczyty na żywo", "Live readings")), Some(&footer), |ui| {
            for (i, metric) in Metric::ALL.into_iter().filter(|m| *m != Metric::Status).enumerate() {
                if i > 0 {
                    ui_kit::divider(ui, pal);
                }
                ui_kit::row(ui, pal, metric.label(), |ui| match data.value(metric) {
                    Some(v) => ui.label(RichText::new(metric.display_text(v)).color(pal.secondary)),
                    None => ui.label(RichText::new("—").color(pal.secondary)),
                });
            }
        });
        if !data.issues.is_empty() {
            ui_kit::group(
                ui,
                pal,
                Some(tr("Problemy", "Issues")),
                Some(tr("Temperatura CPU wymaga uruchomienia programu jako administrator.", "CPU temperature requires running the program as administrator.")),
                |ui| {
                    for (i, (source, issue)) in data.issues.iter().enumerate() {
                        if i > 0 {
                            ui_kit::divider(ui, pal);
                        }
                        padded(ui, |ui| {
                            ui.label(RichText::new(*source).strong().color(pal.label));
                            ui.label(RichText::new(issue).color(Color32::from_rgb(255, 159, 10)));
                        });
                    }
                },
            );
        }
    }

    /// Rysuje karte wysrodkowana w ramce podgladu, jak najwieksza (do 160%).
    fn paint_preview(&self, ui: &egui::Ui, stage: Rect, widget: &WidgetConfig) {
        let inner = stage.shrink(PREVIEW_PADDING);
        let zoom = (inner.width() / widget.size[0]).min(inner.height() / widget.size[1]).min(PREVIEW_MAX_ZOOM);
        let rect = Rect::from_center_size(stage.center(), Vec2::from(widget.size) * zoom);
        let painter = ui.painter().with_clip_rect(stage);
        self.paint_widget_at(ui.ctx(), &painter, widget, rect, zoom);
    }
}

/// To, od czego zalezy szerokosc tresci paska kompaktowego (bez czcionki - ta skaluje szerokosc
/// proporcjonalnie). `None` dla innych typow kart, wiec ich zmiany nie dopasowuja szerokosci.
fn strip_content_key(w: &WidgetConfig) -> Option<(Vec<Metric>, [bool; 5], &str, WidgetIcon)> {
    (w.kind == WidgetKind::Strip).then(|| {
        let s = &w.strip;
        (
            w.extra.iter().map(|e| e.metric).collect(),
            [s.show_labels, s.show_min_max, s.separators, s.sparkline, w.show_title],
            w.display_title(),
            w.icon,
        )
    })
}

/// "Obciazenie CPU" -> "obciazenie CPU" (skroty jak CPU/GPU/VRAM zostaja wielkimi literami,
/// takze na poczatku: "CPU load" zostaje bez zmian).
fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if !chars.clone().next().is_some_and(char::is_uppercase) => first.to_lowercase().chain(chars).collect(),
        _ => text.to_owned(),
    }
}

/// Wysokosc ramki podgladu dopasowana do karty: karta pokazana w powiekszeniu do 160%
/// (ograniczonym szerokoscia okna), ramka rosnie razem z karta, gdy dochodza metryki.
fn preview_stage_height(available_width: f32, widget: &WidgetConfig) -> f32 {
    let zoom = ((available_width - 2.0 * PREVIEW_PADDING) / widget.size[0]).min(PREVIEW_MAX_ZOOM);
    (widget.size[1] * zoom + 2.0 * PREVIEW_PADDING).clamp(PREVIEW_MIN_HEIGHT, PREVIEW_MAX_HEIGHT)
}

pub(super) fn padded(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new().inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add_contents(ui);
    });
}

/// Typy kart w wierszach po 3 - w jednym nie mieszcza sie w panelu.
fn kind_picker(ui: &mut egui::Ui, pal: &Palette, kind: &mut WidgetKind, options: &[(WidgetKind, &str)]) {
    for (i, row) in options.chunks(3).enumerate() {
        ui.push_id(i, |ui| ui_kit::segmented(ui, pal, kind, row));
    }
}

/// Wybor miejsca na ekranie: siatka 3x3 jak pola na podgladzie; zwraca `true` po zmianie.
pub(super) fn anchor_picker(ui: &mut egui::Ui, pal: &Palette, anchor: &mut Anchor, with_free: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(132.0, 78.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(7), pal.control_track.gamma_multiply(0.6));
        let cell = rect.size() / 3.0;
        for (i, option) in Anchor::CELLS.into_iter().enumerate() {
            if option == Anchor::Free && !with_free {
                continue;
            }
            let min = rect.min + vec2((i % 3) as f32, (i / 3) as f32) * cell;
            let area = Rect::from_min_size(min, cell).shrink(3.0);
            let response = ui.interact(area, ui.scope_id().with(("anchor", i)), Sense::click()).on_hover_text(option.label());
            let color = if *anchor == option {
                pal.accent
            } else if response.hovered() {
                pal.secondary
            } else {
                pal.control_track
            };
            ui.painter().rect_filled(area, CornerRadius::same(4), color);
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && *anchor != option {
                *anchor = option;
                changed = true;
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new(anchor.label()).color(pal.label));
    });
    changed
}

/// Skrot narysowany jako rzad klockow-klawiszy: [Ctrl] + [Shift] + [O].
fn keycaps(ui: &mut egui::Ui, pal: &Palette, parts: &[String]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // W wierszu wyrownanym do prawej elementy ukladaja sie od prawej - odwracamy kolejnosc,
        // zeby skrot zawsze czytal sie "Ctrl + Shift + O".
        let ordered: Vec<&String> = if ui.layout().prefer_right_to_left() {
            parts.iter().rev().collect()
        } else {
            parts.iter().collect()
        };
        for (i, part) in ordered.into_iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("+").color(pal.secondary));
            }
            keycap(ui, pal, part, false);
        }
    });
}

fn keycap(ui: &mut egui::Ui, pal: &Palette, text: &str, active: bool) -> egui::Response {
    let font = FontId::proportional(13.0);
    let color = if active { Color32::WHITE } else { pal.label };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = vec2((galley.size().x + 18.0).max(30.0), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let fill = if active { pal.accent } else { pal.group };
    // Dolna krawedz ciemniejsza - klocek wyglada jak klawisz.
    painter.rect_filled(rect.translate(vec2(0.0, 2.0)), CornerRadius::same(7), pal.separator.gamma_multiply(3.0));
    painter.rect_filled(rect, CornerRadius::same(7), fill);
    painter.rect_stroke(rect, CornerRadius::same(7), Stroke::new(1.0, pal.separator), StrokeKind::Inside);
    painter.galley(rect.center() - galley.size() * 0.5, galley, color);
    response
}

/// Klocek-modyfikator do wlaczania/wylaczania klikiem.
fn keycap_toggle(ui: &mut egui::Ui, pal: &Palette, text: &str, on: &mut bool) {
    if keycap(ui, pal, text, *on).on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *on = !*on;
    }
}

/// Lista wyboru urzadzenia (dysk / karta sieciowa): "Wszystkie" (pusty napis) albo jedno z `options`.
/// Wybrane urzadzenie, ktorego teraz nie ma (odlaczone), zostaje na liscie z dopiskiem.
fn device_combo(ui: &mut egui::Ui, id: &str, selected: &mut String, options: &[String]) -> bool {
    let all = tr("Wszystkie", "All");
    let missing = !selected.is_empty() && !options.contains(selected);
    let current = selected.clone();
    let label = |name: &str| {
        if name.is_empty() {
            all.to_owned()
        } else if missing && name == current {
            format!("{name} ({})", tr("niedostępny", "unavailable"))
        } else {
            name.to_owned()
        }
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(label(&current)).show_ui(ui, |ui| {
        let extra = missing.then_some(current.as_str());
        for name in std::iter::once("").chain(options.iter().map(String::as_str)).chain(extra) {
            if ui.selectable_label(current == name, label(name)).clicked() && current != name {
                *selected = name.to_owned();
                changed = true;
            }
        }
    });
    changed
}

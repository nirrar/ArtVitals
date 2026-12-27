//! Glowna aplikacja: overlay (glowny viewport) + okno konfiguracji (drugi viewport).
//!
//! Overlay to przezroczyste okno na caly monitor, zawsze na wierzchu i zawsze
//! click-through - tylko wyswietla karty, nigdy nie przechwytuje myszy ani klawiatury,
//! wiec nie przeszkadza w grze. Cala konfiguracja (przeciaganie, rozmiar, przypinanie,
//! wlasciwosci) odbywa sie w osobnym, zwyklym oknie na pulpicie (`settings.rs`),
//! a zmiany sa widoczne na overlayu na zywo.
//! Okno konfiguracji otwiera/zamyka globalny skrot. Zapis do config.toml jest automatyczny,
//! z opoznieniem, zeby nie pisac pliku przy kazdej klatce przeciagania.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Id, Rect, ThemePreference, ViewportCommand, ViewportId, pos2, vec2};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::groups;
use super::hotkey::{HotkeySlot, Hotkeys};
use super::tray::{Tray, TrayCommand};
use crate::single_instance::InstanceGuard;
use super::win32::{LayeredFix, fix_overlay_window, keep_on_top};
use super::watcher::ConfigWatcher;
use crate::config::{self, Anchor, Config, LayoutStep, PanelTheme, WidgetConfig, WidgetKind, default_accent, default_icon};
use crate::i18n::tr;
use crate::metrics::Metric;
use crate::recording::{self, Status};
use crate::sensors::{SensorHub, fps};
use crate::widgets::{self, PaintContext, WidgetValues};

const AUTOSAVE_DELAY: Duration = Duration::from_millis(600);
/// Jak dlugo widac komunikat o zapisanym nagraniu.
const NOTICE_DURATION: Duration = Duration::from_secs(8);
/// Nazwa ukladu po przelaczeniu skrotem - krotko, bo zaslania gre.
const LAYOUT_NOTICE_DURATION: Duration = Duration::from_millis(2500);
/// Co ile sprawdzac, czy uruchomiono gre z wlasnym ukladem kart.
const GAME_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// Co ile sprawdzac, czy overlay nie wyladowal pod gra.
const ON_TOP_CHECK_INTERVAL: Duration = Duration::from_millis(500);

/// Operacje na kartach zbierane w trakcie rysowania UI i wykonywane po nim.
pub(super) enum WidgetAction {
    TogglePin(u64),
    SetKind(u64, WidgetKind),
    SetMetric(u64, Metric),
    Duplicate(u64),
    BringToFront(u64),
    Delete(u64),
    Add(Metric, WidgetKind),
}

pub struct OverlayApp {
    pub(super) config: Config,
    pub(super) sensors: SensorHub,
    pub(super) updates: crate::update::Updates,
    pub(super) hotkeys: Hotkeys,
    tray: Option<Tray>,
    /// Ustawiane, gdy ktos uruchomi program drugi raz - wtedy otwieramy okno konfiguracji.
    show_requested: Arc<AtomicBool>,
    /// Ile klatek jeszcze probowac naprawic styl okna overlaya (patrz `win32`).
    layered_fix_attempts: u32,
    last_on_top_check: Instant,
    watcher: ConfigWatcher,
    pub(super) settings_open: bool,
    pub(super) settings: super::settings::SettingsState,
    dirty_since: Option<Instant>,
    last_saved_text: String,
    /// Komunikat w oknie konfiguracji (tresc, czy blad).
    pub(super) status: Option<(String, bool)>,
    /// Komunikat na gorze overlaya (tresc, czy blad, do kiedy).
    notice: Option<(String, bool, Instant)>,
    /// Ostatnio wykryta gra: (PID, plik exe); zostaje do jej zamkniecia, takze po Alt+Tab.
    pub(super) running_game: Option<(u32, String)>,
    last_game_check: Instant,
    window_fitted: bool,
    /// Obszar monitora w punktach - uklad wspolrzednych kart.
    pub(super) screen: Rect,
    /// Automatyczne zrzuty do README (tylko build debug, `ARTVITALS_DOC_SHOTS`).
    #[cfg(debug_assertions)]
    pub(super) doc_shots: Option<super::doc_shots::DocShots>,
}

impl OverlayApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config, instance: InstanceGuard) -> Self {
        let ctx = &cc.egui_ctx;
        crate::icons::install(ctx);
        let show_requested = instance.listen(ctx);
        let tray = Tray::new(ctx);
        let sensors = SensorHub::start(ctx.clone(), config.sensor_timing());
        let mut hotkeys = Hotkeys::new(ctx);
        let mut status = None;
        for slot in HotkeySlot::ALL {
            if let Err(err) = hotkeys.set(slot, slot.text(&config)) {
                log::error!("{err}");
                status = Some((err, true));
            }
        }
        // Testy i zrzuty do README: nagranie od razu po starcie (`ARTVITALS_RECORD=<sekundy>`).
        #[cfg(debug_assertions)]
        if let Some(seconds) = std::env::var("ARTVITALS_RECORD").ok().and_then(|s| s.parse().ok()) {
            sensors.recorder.start(Some(Duration::from_secs(seconds)), config.frame_generation);
        }
        apply_style(ctx, config.panel_theme);
        let last_saved_text = config.to_toml().unwrap_or_default();
        // Okno moze byc wylaczone przy starcie - wtedy o zmianach mowi krotki komunikat nad pulpitem.
        let notice = (!config.show_settings_on_start && has_unseen_changes(&config)).then(|| {
            let keys = super::hotkey::hotkey_parts(&config.settings_hotkey).join("+");
            let text = format!("ArtVitals {} · {} {keys}", crate::VERSION, tr("co nowego:", "what's new:"));
            (text, false, Instant::now() + NOTICE_DURATION)
        });
        Self {
            watcher: ConfigWatcher::start(ctx),
            settings_open: config.show_settings_on_start,
            settings: Default::default(),
            config,
            sensors,
            updates: Default::default(),
            hotkeys,
            tray,
            show_requested,
            layered_fix_attempts: 600,
            last_on_top_check: Instant::now(),
            dirty_since: None,
            last_saved_text,
            status,
            notice,
            running_game: None,
            last_game_check: Instant::now(),
            window_fitted: false,
            screen: Rect::from_min_size(egui::Pos2::ZERO, vec2(1920.0, 1080.0)),
            #[cfg(debug_assertions)]
            doc_shots: super::doc_shots::DocShots::from_env(),
        }
    }

    /// Czy trzeba pokazac liste zmian po aktualizacji.
    pub(super) fn just_updated(&self) -> bool {
        has_unseen_changes(&self.config)
    }

    pub(super) fn mark_dirty(&mut self) {
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    fn save_now(&mut self) {
        self.dirty_since = None;
        match config::save(&self.config) {
            Ok(text) => self.last_saved_text = text,
            Err(err) => {
                log::error!("Zapis konfiguracji nieudany: {err}");
                self.status = Some((format!("{} {err}", crate::i18n::tr("Nie udało się zapisać konfiguracji:", "Couldn't save the configuration:")), true));
            }
        }
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if let Some(since) = self.dirty_since {
            if !self.settings.is_dragging() && since.elapsed() >= AUTOSAVE_DELAY {
                self.save_now();
            } else {
                ctx.request_repaint_after(AUTOSAVE_DELAY);
            }
        }
    }

    /// Przeladowanie po recznej edycji pliku; wlasne zapisy sa pomijane po porownaniu tresci.
    fn reload_if_changed(&mut self, ctx: &egui::Context) {
        if !self.watcher.take_changed() {
            return;
        }
        let Ok(text) = std::fs::read_to_string(config::config_path()) else {
            return;
        };
        if text == self.last_saved_text {
            return;
        }
        match Config::from_toml(&text) {
            Ok(new_config) => {
                log::info!("Przeladowano config.toml po zmianie z zewnatrz");
                self.last_saved_text = text;
                self.apply_config(ctx, new_config);
                self.status = Some((crate::i18n::tr("Wczytano zmiany z config.toml", "Loaded changes from config.toml").to_owned(), false));
            }
            Err(err) => {
                log::warn!("config.toml ma blad, pomijam: {err}");
                self.status = Some((format!("{} {err}", crate::i18n::tr("Błąd w config.toml:", "Error in config.toml:")), true));
            }
        }
    }

    pub(super) fn apply_config(&mut self, ctx: &egui::Context, new_config: Config) {
        if let Err(err) = self.hotkeys.replace(&self.config, &new_config) {
            self.status = Some((err, true));
        }
        if new_config.panel_theme != self.config.panel_theme {
            apply_style(ctx, new_config.panel_theme);
        }
        self.sensors.set_timing(new_config.sensor_timing());
        let game = self.config.active_game().map(str::to_owned);
        self.config = new_config;
        // Globalna skala tekstu musi pasowac do wczytanej/przywroconej konfiguracji.
        self.config.sanitize();
        self.show_layout(ctx, game.as_deref());
        self.drop_stale_selection();
    }

    pub(super) fn set_panel_theme(&mut self, ctx: &egui::Context, theme: PanelTheme) {
        self.config.panel_theme = theme;
        apply_style(ctx, theme);
        self.mark_dirty();
    }

    pub(super) fn timing_changed(&mut self) {
        self.sensors.set_timing(self.config.sensor_timing());
        self.mark_dirty();
    }

    /// Pokazuje uklad gry, gotowy albo glowny (`None`); karty z szablonu dopasowuje do tresci.
    pub(super) fn show_layout(&mut self, ctx: &egui::Context, game: Option<&str>) {
        if self.config.active_game() == game {
            return;
        }
        if self.config.show_layout(game) {
            self.fit_all_strips(ctx);
            self.config.mark_pristine();
        }
        // Cofanie dotyczy jednego ukladu - krok z innego podmienilby wszystkie karty.
        self.settings.history = Default::default();
        self.settings.deselect();
        log::info!("Uklad kart: {}", game.unwrap_or("glowny"));
    }

    pub(super) fn fit_all_strips(&mut self, ctx: &egui::Context) {
        let strips: Vec<u64> = self.config.widgets.iter().filter(|w| w.kind == WidgetKind::Strip).map(|w| w.id).collect();
        for id in strips {
            self.fit_strip(ctx, id);
        }
    }

    /// Wykrywa uruchomiona gre i przelacza uklad. Nie korzysta z pomiaru FPS, wiec dziala bez administratora.
    fn follow_running_game(&mut self, ctx: &egui::Context) {
        if self.last_game_check.elapsed() >= GAME_CHECK_INTERVAL {
            self.last_game_check = Instant::now();
            let previous = self.running_game.clone();
            if self.running_game.as_ref().is_some_and(|(pid, _)| !fps::process_running(*pid)) {
                self.running_game = None;
            }
            if let Some(pid) = fps::foreground_pid()
                && pid != std::process::id()
                && self.running_game.as_ref().is_none_or(|(running, _)| *running != pid)
                && let Some(exe) = fps::process_exe_name(pid)
            {
                let known = |exe: &str| self.config.game_for_exe(exe).is_some();
                // Inny program na pelnym ekranie (np. film) nie zastepuje dzialajacej gry z ukladem.
                let keep = self.running_game.as_ref().is_some_and(|(_, running)| known(running));
                if known(&exe) || (!keep && fps::has_game_window(pid)) {
                    self.running_game = Some((pid, exe));
                }
            }
            if self.running_game != previous {
                self.settings.layout_pick = None;
            }
        }
        if self.settings.is_dragging() {
            return;
        }
        let wanted = self.settings.layout_pick.clone().unwrap_or_else(|| self.config.wanted_layout(self.game_layout()));
        self.show_layout(ctx, wanted.as_deref());
    }

    /// Uklad, ktory automatyczne wykrywanie wlacza dla dzialajacej gry.
    fn game_layout(&self) -> Option<String> {
        let (_, exe) = self.running_game.as_ref().filter(|_| self.config.game_layouts)?;
        self.config.game_for_exe(exe).filter(|game| !self.config.disabled_games.contains(game))
    }

    /// Skrot w grze: nastepny uklad kart. Pokazuje na chwile jego nazwe.
    fn next_layout(&mut self, ctx: &egui::Context) {
        if self.settings.is_dragging() {
            return;
        }
        let game = self.game_layout();
        let own_forced = self.settings.layout_pick == Some(None);
        match self.config.next_layout(game.is_some(), own_forced) {
            LayoutStep::Setup(setup) => self.choose_setup(ctx, Some(setup)),
            LayoutStep::Own => self.choose_setup(ctx, None),
            LayoutStep::Auto => {
                self.config.setup.clear();
                self.settings.layout_pick = None;
                self.show_layout(ctx, game.as_deref());
                self.mark_dirty();
            }
        }
        let name = self.config.active_game().map_or_else(|| tr("Mój układ", "My layout"), config::game_name).to_owned();
        self.notice = Some((name, false, Instant::now() + LAYOUT_NOTICE_DURATION));
    }

    pub(super) fn close_settings(&mut self) {
        self.cancel_drag();
        self.settings_open = false;
        self.settings.reset_interaction();
        if self.dirty_since.is_some() {
            self.save_now();
        }
    }

    /// Dopasowanie okna overlaya do monitora - rozmiar monitora jest znany dopiero po starcie okna.
    ///
    /// Okno jest o 1 punkt nizsze niz monitor. Okno bez ramki, zawsze na wierzchu i pokrywajace
    /// DOKLADNIE caly monitor Windows i sterownik (OpenGL na DXGI, NVIDIA) traktuja jak aplikacje
    /// pelnoekranowa i przelaczaja w tryb bezposredniej prezentacji (independent flip) - wtedy
    /// przezroczystosc znika i caly ekran robi sie czarny (np. po wyjsciu z gry, przy Alt+Tab).
    fn fit_window(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        if let Some(size) = monitor {
            self.screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            if !self.window_fitted {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::Pos2::ZERO));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size - vec2(0.0, 1.0)));
                self.window_fitted = true;
            }
        }
    }

    /// Okno warstwowe bez atrybutow nie jest rysowane, a DWM dorysowuje mu ramke - poprawiamy
    /// to w pierwszych klatkach (patrz `win32`).
    fn fix_overlay_visibility(&mut self, ctx: &egui::Context) {
        if self.layered_fix_attempts == 0 {
            return;
        }
        match fix_overlay_window(crate::OVERLAY_TITLE) {
            LayeredFix::Applied => {
                log::info!("Okno overlaya gotowe (atrybuty warstwy ustawione)");
                self.layered_fix_attempts = 0;
            }
            LayeredFix::NotYet => {
                self.layered_fix_attempts -= 1;
                if self.layered_fix_attempts == 0 {
                    log::warn!("Nie znaleziono warstwowego okna overlaya - poprawka pominieta");
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
            LayeredFix::Failed(err) => {
                log::error!("SetLayeredWindowAttributes: {err}");
                self.layered_fix_attempts = 0;
            }
        }
    }

    /// Wywolywane przy kazdej klatce - overlay i tak budzi sie po kazdym odczycie czujnikow.
    fn keep_overlay_on_top(&mut self) {
        let shown = self.config.overlay_visible || self.recording_badge_shown();
        if !shown || self.last_on_top_check.elapsed() < ON_TOP_CHECK_INTERVAL {
            return;
        }
        self.last_on_top_check = Instant::now();
        if keep_on_top(crate::OVERLAY_TITLE) {
            log::info!("Overlay byl przykryty innym oknem - przywrocono na wierzch");
        }
    }

    fn toggle_overlay(&mut self) {
        self.config.overlay_visible = !self.config.overlay_visible;
        self.mark_dirty();
    }

    /// Start albo stop nagrywania sesji (skrot, zasobnik, okno konfiguracji).
    pub(super) fn toggle_recording(&mut self) {
        match self.sensors.recorder.status() {
            Status::Idle => {
                self.notice = None;
                let seconds = self.config.record_seconds;
                self.sensors.recorder.start((seconds > 0).then(|| Duration::from_secs(seconds.into())), self.config.frame_generation);
            }
            Status::Recording(_) => self.sensors.recorder.request_stop(),
            Status::Saving => {}
        }
    }

    pub(super) fn open_last_report(&mut self) {
        let result = match recording::latest_report() {
            Some(report) => recording::open(&report).map_err(|err| err.to_string()),
            None => Err(tr("Nie ma jeszcze żadnego raportu", "There are no reports yet").to_owned()),
        };
        if let Err(err) = result {
            self.notice = Some((err.clone(), true, Instant::now() + NOTICE_DURATION));
            self.status = Some((err, true));
        }
    }

    /// Odbiera wynik zapisu nagrania i pokazuje go na overlayu oraz w oknie konfiguracji.
    fn poll_recording(&mut self) {
        let Some(result) = self.sensors.recorder.take_result() else { return };
        let (text, is_error) = match result {
            Ok(saved) => {
                let mut text = format!("{} · {}", tr("Raport zapisany", "Report saved"), recording::clock_text(saved.duration_s));
                if let (Some(avg), Some(low1)) = (saved.summary.avg_fps, saved.summary.low1_fps) {
                    text += &format!(" · {} {avg:.0} FPS · 1% low {low1:.0}", tr("śr.", "avg"));
                }
                (text, false)
            }
            Err(err) => (format!("{} {err}", tr("Nie udało się zapisać nagrania:", "Couldn't save the recording:")), true),
        };
        self.notice = Some((text.clone(), is_error, Instant::now() + NOTICE_DURATION));
        self.status = Some((text, is_error));
    }

    pub(super) fn check_for_updates(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.updates.check(move || ctx.request_repaint());
    }

    fn recording_badge_shown(&self) -> bool {
        self.notice.is_some() || self.sensors.recorder.status() != Status::Idle
    }

    /// Znacznik nagrywania na gorze ekranu. Widoczny takze przy ukrytym overlayu - inaczej nie byloby
    /// wiadomo, czy skrot zadzialal.
    fn paint_recording_badge(&mut self, ctx: &egui::Context, painter: &egui::Painter) {
        if self.notice.as_ref().is_some_and(|(_, _, until)| Instant::now() > *until) {
            self.notice = None;
        }
        let red = Color32::from_rgb(255, 69, 58);
        let (text, dot) = match (self.sensors.recorder.status(), &self.notice) {
            (Status::Saving, _) => (tr("Zapisywanie raportu…", "Saving report…").to_owned(), Color32::from_rgb(255, 196, 64)),
            (_, Some((text, is_error, _))) => (text.clone(), if *is_error { red } else { Color32::from_rgb(120, 226, 84) }),
            (Status::Recording(seconds), None) => (format!("REC  {}", recording::clock_text(seconds)), red),
            (Status::Idle, None) => return,
        };
        ctx.request_repaint_after(Duration::from_millis(500));
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0 * config::text_scale()), Color32::WHITE);
        let size = galley.size() + vec2(42.0, 14.0);
        let mut rect = Rect::from_min_size(pos2(self.screen.center().x - size.x * 0.5, 12.0), size);
        if self.config.overlay_visible {
            // Znacznik schodzi pod karty stojace na srodku gornej krawedzi.
            let mut cards: Vec<Rect> = self.config.widgets.iter().map(groups::widget_rect).collect();
            cards.sort_by(|a, b| a.top().total_cmp(&b.top()));
            for card in cards {
                if card.intersects(rect) && card.bottom() + 8.0 + size.y < self.screen.bottom() {
                    rect = rect.translate(vec2(0.0, card.bottom() + 8.0 - rect.top()));
                }
            }
        }
        painter.rect_filled(rect, size.y * 0.5, Color32::from_rgba_unmultiplied(14, 20, 34, 225));
        painter.circle_filled(pos2(rect.left() + 18.0, rect.center().y), 5.0, dot);
        painter.galley(pos2(rect.left() + 30.0, rect.center().y - galley.size().y * 0.5), galley, Color32::WHITE);
    }

    /// Otwiera okno konfiguracji (albo wyciaga je na wierzch, jesli juz jest otwarte).
    fn open_settings(&mut self, ctx: &egui::Context) {
        self.settings_open = true;
        ctx.send_viewport_cmd_to(super::settings::viewport_id(), ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(super::settings::viewport_id(), ViewportCommand::Focus);
    }

    pub(super) fn quit(&mut self, ctx: &egui::Context) {
        if self.dirty_since.is_some() {
            self.save_now();
        }
        // Trwajace nagranie nie moze przepasc przy zamykaniu programu.
        self.sensors.recorder.finish_blocking();
        self.sensors.stop();
        crate::sensors::fps::stop_session();
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    pub(super) fn apply_action(&mut self, action: WidgetAction) {
        let widgets = &mut self.config.widgets;
        let find = |widgets: &[WidgetConfig], id: u64| widgets.iter().position(|w| w.id == id);
        match action {
            WidgetAction::TogglePin(id) => {
                if let Some(i) = find(widgets, id) {
                    widgets[i].pinned = !widgets[i].pinned;
                }
            }
            WidgetAction::SetKind(id, kind) => {
                if let Some(i) = find(widgets, id) {
                    widgets[i].set_kind(kind);
                }
            }
            WidgetAction::SetMetric(id, metric) => {
                if let Some(i) = find(widgets, id) {
                    change_metric(&mut widgets[i], metric);
                }
            }
            WidgetAction::Duplicate(id) => {
                if let Some(i) = find(widgets, id) {
                    let mut copy = widgets[i].clone();
                    copy.id = self.config.next_widget_id();
                    copy.pinned = false;
                    let moved = Rect::from_min_size(pos2(copy.pos[0] + 16.0, copy.pos[1] + 16.0), copy.size.into());
                    copy.pos = clamp_to_screen(moved, self.screen).min.into();
                    self.settings.select_card(copy.id);
                    // W grupie kopia staje zaraz za oryginalem.
                    self.config.widgets.insert(i + 1, copy);
                }
            }
            WidgetAction::BringToFront(id) => {
                if let Some(i) = find(widgets, id) {
                    let widget = widgets.remove(i);
                    widgets.push(widget);
                }
            }
            WidgetAction::Delete(id) => {
                widgets.retain(|w| w.id != id);
                if self.settings.selected == Some(id) {
                    self.settings.selected = None;
                }
            }
            WidgetAction::Add(metric, kind) => {
                let id = self.config.next_widget_id();
                // Nowa karta pod najnizsza istniejaca, zeby nie przykryc innych.
                let y = self
                    .config
                    .widgets
                    .iter()
                    .map(|w| w.pos[1] + w.size[1] + 8.0)
                    .fold(16.0, f32::max);
                let mut widget = config::suggested_widget(id, metric, kind, [16.0, y]);
                if widget.kind == WidgetKind::Fans {
                    // Wysokosc karty pod liczbe wykrytych wentylatorow.
                    let rows = widgets::fan_rows(&self.sensors.lock(), None).len();
                    widget.size[1] = widgets::fans_card_height(rows, config::text_scale());
                }
                let rect = Rect::from_min_size(widget.pos.into(), widget.size.into());
                widget.pos = clamp_to_screen(rect, self.screen).min.into();
                // Do ostatnio uzywanej grupy; gdy sa tylko karty dowolne, nowa tez jest dowolna.
                let widgets = &self.config.widgets;
                widget.anchor = match widgets.iter().rev().find(|w| w.anchor != Anchor::Free) {
                    Some(last) => last.anchor,
                    None if widgets.is_empty() => Anchor::TopLeft,
                    None => Anchor::Free,
                };
                self.config.widgets.push(widget);
                self.settings.select_card(id);
            }
        }
        self.mark_dirty();
    }

    /// Rysuje wszystkie karty w ich pozycjach ekranowych (overlay i podglad w oknie konfiguracji).
    pub(super) fn paint_widgets(&self, ctx: &egui::Context, painter: &egui::Painter) {
        for widget in &self.config.widgets {
            let rect = Rect::from_min_size(widget.pos.into(), widget.size.into());
            self.paint_widget_at(ctx, painter, widget, rect, 1.0);
        }
    }

    /// Dopasowuje szerokosc paska kompaktowego do jego tresci (inne typy kart bez zmian).
    pub(super) fn fit_strip(&mut self, ctx: &egui::Context, id: u64) {
        let Some(widget) = self.config.widgets.iter_mut().find(|w| w.id == id && w.kind == WidgetKind::Strip) else {
            return;
        };
        let data = self.sensors.lock();
        let values = WidgetValues {
            primary: data.value(widget.metric),
            extras: widget.extra.iter().map(|e| (e.metric, data.value(e.metric))).collect(),
            fan_angles: Vec::new(),
        };
        // Malarz tylko do mierzenia tekstu - nic nie rysuje.
        let painter = ctx.layer_painter(egui::LayerId::background());
        let width = widgets::strip_fit_width(&painter, &data, widget, &values);
        drop(data);
        widget.size[0] = width.clamp(widget.kind.min_size()[0], self.screen.width());
        let rect = Rect::from_min_size(widget.pos.into(), widget.size.into());
        widget.pos = clamp_to_screen(rect, self.screen).min.into();
        self.mark_dirty();
    }

    /// Rysuje jedna karte w dowolnym prostokacie z danym powiekszeniem (podglad w oknie edycji).
    pub(super) fn paint_widget_at(
        &self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        widget: &WidgetConfig,
        rect: Rect,
        zoom: f32,
    ) {
        let data = self.sensors.lock();
        let pc = PaintContext {
            painter,
            data: &data,
            opacity: self.config.overlay_opacity,
            history_len: self.config.history_len(),
            zoom,
        };
        let values = WidgetValues {
            primary: animated(ctx, self.config.animations && !widget.metric.is_state(), widget.id, 0, data.value(widget.metric)),
            extras: widget
                .extra
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let animate = self.config.animations && !e.metric.is_state();
                    (e.metric, animated(ctx, animate, widget.id, i as u8 + 1, data.value(e.metric)))
                })
                .collect(),
            fan_angles: if widget.kind == WidgetKind::Fans {
                fan_angles(ctx, self.config.animations, widget.id, &widgets::fan_rows(&data, Some(widget)))
            } else {
                Vec::new()
            },
        };
        widgets::paint_widget(&pc, rect, widget, &values);
    }
}

impl eframe::App for OverlayApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.fit_window(ctx);
        self.fix_overlay_visibility(ctx);
        self.keep_overlay_on_top();
        for slot in self.hotkeys.take_pressed() {
            match slot {
                HotkeySlot::Overlay => self.toggle_overlay(),
                HotkeySlot::Recording => self.toggle_recording(),
                HotkeySlot::Layout => self.next_layout(ctx),
                HotkeySlot::Settings => {
                    if self.settings_open {
                        self.close_settings();
                    } else {
                        self.open_settings(ctx);
                    }
                }
            }
        }
        if self.show_requested.swap(false, Ordering::Relaxed) {
            self.open_settings(ctx);
        }
        let commands = self.tray.as_ref().map(|t| t.take_commands()).unwrap_or_default();
        for command in commands {
            match command {
                TrayCommand::OpenSettings => self.open_settings(ctx),
                TrayCommand::ToggleOverlay => {
                    self.toggle_overlay();
                    if let Some(tray) = &mut self.tray {
                        tray.invalidate();
                    }
                }
                TrayCommand::ToggleRecording => self.toggle_recording(),
                TrayCommand::OpenReport => self.open_last_report(),
                TrayCommand::Quit => self.quit(ctx),
            }
        }
        if let Some(tray) = &mut self.tray {
            tray.sync_overlay_visible(self.config.overlay_visible);
            tray.sync_recording(matches!(self.sensors.recorder.status(), Status::Recording(_)));
            tray.sync_language();
        }
        self.poll_recording();
        if self.config.check_updates && self.updates.due() {
            self.check_for_updates(ctx);
        }
        self.reload_if_changed(ctx);
        self.follow_running_game(ctx);
        #[cfg(debug_assertions)]
        self.run_doc_shots(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        groups::arrange(&mut self.config, self.screen);
        #[cfg(debug_assertions)]
        let hidden_for_shots = self.doc_shots.as_ref().is_some_and(|s| s.hide_overlay);
        #[cfg(not(debug_assertions))]
        let hidden_for_shots = false;
        let overlay_shown = self.config.overlay_visible && !hidden_for_shots;
        if overlay_shown {
            self.paint_widgets(&ctx, ui.painter());
        }
        if !hidden_for_shots {
            self.paint_recording_badge(&ctx, ui.painter());
        }
        // Okno konfiguracji ma podglad kart, wiec tez moze pokazywac wykres czasu klatki.
        let frame_graph_shown = self.settings_open || (overlay_shown && self.config.widgets.iter().any(shows_frame_times));
        self.sensors.set_frame_graph_wanted(frame_graph_shown);
        if self.settings_open {
            self.show_settings_window(&ctx);
        }
        self.autosave(&ctx);
    }
}

impl Drop for OverlayApp {
    fn drop(&mut self) {
        self.sensors.recorder.finish_blocking();
        self.sensors.stop();
        crate::sensors::fps::stop_session();
        if self.dirty_since.is_some() {
            self.save_now();
        }
    }
}

/// Czas plynnego przejscia wartosci na karcie po nowym odczycie.
const VALUE_ANIMATION_S: f64 = 0.35;
/// Odstep klatek animacji (~30 FPS). Wbudowane animacje egui przerysowuja z czestotliwoscia
/// monitora (np. 144 Hz) - przy otwartym oknie konfiguracji to kilkadziesiat % rdzenia,
/// bo kazda klatka rysuje tez overlay na caly ekran.
const VALUE_ANIMATION_FRAME: Duration = Duration::from_millis(33);

/// Stan animacji jednej wartosci (pamiec egui, wspolna dla obu okien).
#[derive(Clone, Copy)]
struct ValueAnimation {
    from: f32,
    to: f32,
    start: f64,
}

impl ValueAnimation {
    fn value_at(&self, now: f64) -> (f32, bool) {
        let t = ((now - self.start) / VALUE_ANIMATION_S).clamp(0.0, 1.0) as f32;
        // Wygaszanie (ease-out): szybki start, miekkie dojscie do celu.
        let eased = 1.0 - (1.0 - t).powi(3);
        (self.from + (self.to - self.from) * eased, t < 1.0)
    }
}

fn animated(ctx: &egui::Context, enabled: bool, widget_id: u64, slot: u8, value: Option<f32>) -> Option<f32> {
    let value = value?;
    if !enabled {
        return Some(value);
    }
    let id = Id::unique(("value_animation", widget_id, slot));
    let now = ctx.input(|i| i.time);
    let (shown, running) = ctx.data_mut(|data| {
        let animation = data.get_temp_mut_or_insert_with(id, || ValueAnimation { from: value, to: value, start: now });
        if animation.to != value {
            // Nowy cel: startujemy od tego, co jest teraz widoczne (bez skoku przy szybkich zmianach).
            let (current, _) = animation.value_at(now);
            *animation = ValueAnimation { from: current, to: value, start: now };
        }
        animation.value_at(now)
    });
    if running {
        ctx.request_repaint_after(VALUE_ANIMATION_FRAME);
    }
    Some(shown)
}

/// Czy karta rysuje czas klatki (metryka glowna albo dodatkowa) - wtedy jej wykres
/// odswiezany jest klatka po klatce.
fn shows_frame_times(widget: &WidgetConfig) -> bool {
    widget.metric == Metric::FrameTime || widget.extra.iter().any(|e| e.metric == Metric::FrameTime)
}

/// Katy wirnikow karty "Wentylatory" - calkowane w czasie, zeby zmiana obrotow nie powodowala
/// skoku polozenia lopatek. Stan trzymany w pamieci egui (wspolnej dla obu okien).
fn fan_angles(ctx: &egui::Context, enabled: bool, widget_id: u64, rows: &[widgets::FanRow]) -> Vec<f32> {
    if !enabled {
        return vec![0.0; rows.len()];
    }
    let now = ctx.input(|i| i.time);
    let mut spinning = false;
    let angles = rows
        .iter()
        .map(|row| {
            let speed = widgets::rotor_speed(row.rpm, row.duty_pct);
            spinning |= speed > 0.0;
            let id = Id::unique(("fan_angle", widget_id, row.id.as_str()));
            ctx.data_mut(|data| {
                let (angle, last) = data.get_temp_mut_or_insert_with(id, || (0.0f32, now));
                // Ograniczenie kroku - po dluzszej przerwie w rysowaniu wirnik nie "przeskakuje".
                let dt = (now - *last).clamp(0.0, 0.1) as f32;
                *angle = (*angle + speed * dt) % std::f32::consts::TAU;
                *last = now;
                *angle
            })
        })
        .collect();
    if spinning {
        ctx.request_repaint_after(VALUE_ANIMATION_FRAME);
    }
    angles
}

/// Zmiana metryki: progi zawsze wracaja do domyslnych (inne jednostki), a kolor i ikona
/// tylko wtedy, gdy uzytkownik ich wczesniej nie zmienial.
/// Nowy uzytkownik (przed przewodnikiem) nie ma czego porownywac - wersje zapisuje koniec przewodnika.
fn has_unseen_changes(config: &Config) -> bool {
    config.guide_seen && config.last_version != crate::VERSION && !crate::whats_new::since(&config.last_version).is_empty()
}

pub(super) fn change_metric(widget: &mut WidgetConfig, metric: Metric) {
    let old = widget.metric;
    if widget.accent == default_accent(old) {
        widget.accent = default_accent(metric);
    }
    if widget.icon == default_icon(old) {
        widget.icon = default_icon(metric);
    }
    let (warn, crit) = metric.default_thresholds();
    widget.warn_threshold = warn;
    widget.crit_threshold = crit;
    widget.metric = metric;
    // Zmiana podzespolu (np. CPU -> GPU) usuwa dodatki, ktore przestaly pasowac.
    widget.drop_mismatched();
    // Wentylatory maja wlasny typ karty - przejscie z/do nich zmienia typ.
    if !widget.kind.fits(metric) {
        widget.set_kind(WidgetKind::for_metric(metric)[0]);
        if widget.kind == WidgetKind::Fans {
            widget.footer = crate::config::WidgetFooter::None;
        }
    }
}

pub(super) fn clamp_to_screen(rect: Rect, screen: Rect) -> Rect {
    let size = rect.size().min(screen.size());
    let min = pos2(
        rect.min.x.clamp(screen.min.x, screen.max.x - size.x),
        rect.min.y.clamp(screen.min.y, screen.max.y - size.y),
    );
    Rect::from_min_size(min, size)
}

fn apply_style(ctx: &egui::Context, theme: PanelTheme) {
    ctx.set_theme(match theme {
        PanelTheme::Dark => ThemePreference::Dark,
        PanelTheme::Light => ThemePreference::Light,
    });
    for egui_theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(egui_theme, |style| {
            style.spacing.item_spacing = vec2(8.0, 6.0);
            style.spacing.button_padding = vec2(10.0, 4.0);
            style.spacing.interact_size.y = 24.0;
            style.visuals.window_corner_radius = CornerRadius::same(12);
            style.visuals.menu_corner_radius = CornerRadius::same(8);
            style.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
            style.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
            style.visuals.widgets.active.corner_radius = CornerRadius::same(6);
            style.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
            style.animation_time = 0.12;
            let accent = super::ui_kit::palette(theme).accent;
            style.visuals.selection.bg_fill = accent;
            style.visuals.hyperlink_color = accent;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_metric_keeps_custom_accent() {
        let mut widget = WidgetConfig::new(1, Metric::CpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        widget.accent = [1, 2, 3];
        change_metric(&mut widget, Metric::GpuTemp);
        assert_eq!(widget.accent, [1, 2, 3]);
        assert_eq!(widget.icon, default_icon(Metric::GpuTemp));
        assert_eq!((widget.warn_threshold, widget.crit_threshold), Metric::GpuTemp.default_thresholds());
    }

    #[test]
    fn change_metric_to_other_device_drops_extras() {
        let mut widget = config::suggested_widget(1, Metric::CpuLoad, WidgetKind::Graph, [0.0, 0.0]);
        assert_eq!(widget.extra.len(), 1);
        assert_eq!(widget.extra[0].metric, Metric::CpuTemp);
        change_metric(&mut widget, Metric::GpuLoad);
        assert!(widget.extra.is_empty());
    }

    #[test]
    fn value_animation_reaches_target() {
        let animation = ValueAnimation { from: 10.0, to: 20.0, start: 1.0 };
        assert_eq!(animation.value_at(1.0), (10.0, true));
        let (middle, running) = animation.value_at(1.0 + VALUE_ANIMATION_S / 2.0);
        assert!(middle > 15.0 && middle < 20.0 && running);
        assert_eq!(animation.value_at(1.0 + VALUE_ANIMATION_S), (20.0, false));
    }

    #[test]
    fn clamp_keeps_widget_on_screen() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let rect = Rect::from_min_size(pos2(780.0, -20.0), vec2(100.0, 50.0));
        let clamped = clamp_to_screen(rect, screen);
        assert_eq!(clamped.min, pos2(700.0, 0.0));
    }
}

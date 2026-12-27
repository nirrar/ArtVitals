//! Panel boczny okna konfiguracji.
//!
//! Bez zaznaczenia: wybor ukladu (wlasny, gotowy albo gry), dodawanie kart, lista kart wedlug miejsca na ekranie,
//! nagrywanie i ustawienia. Z zaznaczona karta - jej ustawienia (`settings::widget_sheet`),
//! z zaznaczona grupa - sposob ukladania jej kart.

use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Vec2, pos2, vec2};

use super::app::{OverlayApp, WidgetAction};
use super::groups;
use super::hotkey::hotkey_parts;
use super::settings::{Sheet, anchor_picker, padded};
use super::ui_kit::{self, Leading, Palette};
use crate::config::{
    self, Anchor, GroupDirection, GroupStyle, LayoutPreset, WidgetConfig, WidgetIcon, WidgetKind, default_accent,
    default_icon, game_name,
};
use crate::games;
use crate::i18n::tr;
use crate::metrics::Metric;
use crate::recording::{self, Status};
use crate::update::State;
use crate::widgets;

/// Karty dodawane najczesciej - kafelki do przeciagniecia na ekran.
const QUICK_CARDS: [Metric; 8] = [
    Metric::Fps,
    Metric::Status,
    Metric::CpuLoad,
    Metric::GpuLoad,
    Metric::CpuTemp,
    Metric::GpuTemp,
    Metric::RamUsage,
    Metric::VramUsage,
];

fn card_row(ui: &mut egui::Ui, pal: &Palette, widget: &WidgetConfig) -> egui::Response {
    let icon = if widget.icon == WidgetIcon::None { default_icon(widget.metric) } else { widget.icon };
    let detail = format!("{}{}", if widget.pinned { "🔒 " } else { "" }, widget.kind.label());
    let color = widgets::accent_color(widget);
    let leading = if icon == WidgetIcon::None { Leading::Glyph(color, crate::icons::CHECK) } else { Leading::Icon(color, icon) };
    ui_kit::nav_row(ui, pal, leading, widget.display_title(), &detail, false)
}

impl OverlayApp {
    pub(super) fn sidebar_ui(&mut self, ui: &mut egui::Ui, pal: &Palette, actions: &mut Vec<WidgetAction>) {
        ui.spacing_mut().scroll.floating = false;
        self.drop_stale_selection();
        let salt = (self.settings.selected, self.settings.selected_group.map(Anchor::label));
        let panel_open = salt != (None, None);
        if panel_open {
            let back = egui::Button::new(RichText::new(tr("‹  Wszystkie karty", "‹  All cards")).size(15.0).color(pal.accent))
                .fill(Color32::TRANSPARENT);
            if ui.add(back).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.settings.deselect();
                return;
            }
        }
        egui::ScrollArea::vertical().id_salt(("sidebar", salt)).auto_shrink([false, false]).show(ui, |ui| {
            if let Some(id) = self.settings.selected {
                if let Some(widget) = self.config.widgets.iter().find(|w| w.id == id) {
                    ui_kit::large_title(ui, pal, widget.display_title());
                }
                self.widget_sheet(ui, pal, id, actions);
            } else if let Some(anchor) = self.settings.selected_group {
                self.group_panel(ui, pal, anchor);
            } else {
                self.home_panel(ui, pal, actions);
            }
        });
    }

    fn home_panel(&mut self, ui: &mut egui::Ui, pal: &Palette, actions: &mut Vec<WidgetAction>) {
        ui.horizontal(|ui| {
            ui_kit::large_title(ui, pal, "ArtVitals");
            ui.label(RichText::new(format!("v{}", crate::VERSION)).size(12.0).color(pal.secondary));
        });
        ui.add_space(8.0);
        self.update_group(ui, pal);
        self.layout_group(ui, pal);
        self.quick_cards(ui, pal, actions);
        self.card_list(ui, pal);

        let footer = format!(
            "{}  ·  {}",
            tr("Pokaż albo ukryj w grze", "Show or hide in game"),
            hotkey_parts(&self.config.overlay_hotkey).join("+")
        );
        let mut changed = false;
        ui_kit::group(ui, pal, Some("Overlay"), Some(&footer), |ui| {
            changed |= ui_kit::row(ui, pal, tr("Widoczny w grze", "Visible in game"), |ui| ui_kit::toggle(ui, pal, &mut self.config.overlay_visible)).changed();
            ui_kit::divider(ui, pal);
            changed |= ui_kit::row(ui, pal, tr("Przyciąganie do siatki", "Snap to grid"), |ui| ui_kit::toggle(ui, pal, &mut self.config.snap_to_grid)).changed();
            ui_kit::divider(ui, pal);
            changed |= ui_kit::row(ui, pal, tr("Przyciąganie do krawędzi", "Snap to edges"), |ui| ui_kit::toggle(ui, pal, &mut self.config.snap_to_edges)).changed();
        });
        if changed {
            self.mark_dirty();
        }
        self.recording_group(ui, pal);
        self.settings_group(ui, pal);
    }

    /// Widoczna tylko, gdy jest nowsza wersja.
    fn update_group(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let State::Newer(version) = self.updates.state() else { return };
        ui_kit::group(ui, pal, None, None, |ui| {
            let text = format!("{} {version} - {}", tr("Jest nowa wersja", "New version"), tr("zobacz na GitHubie", "see it on GitHub"));
            if ui_kit::action_row(ui, pal, &text, pal.accent).clicked()
                && let Err(err) = recording::open(version.url().as_ref())
            {
                self.status = Some((err.to_string(), true));
            }
        });
    }

    /// Wybor ukladu: wlasny, gotowy albo gry. Karty kazdego sa osobne, wiec zawsze mozna wrocic do wlasnych.
    fn layout_group(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let ctx = ui.ctx().clone();
        let active = self.config.active_game().map(str::to_owned);
        let setup = active.as_deref().and_then(LayoutPreset::by_key);
        let mine = tr("Mój układ", "My layout");
        // Dzialajaca gra spoza listy - mozna jej dodac wlasny uklad.
        let new_game = self.running_game.as_ref().map(|(_, exe)| exe.clone()).filter(|exe| self.config.game_for_exe(exe).is_none());
        let known = |key: &str| games::by_key(key).is_some() || LayoutPreset::by_key(key).is_some();
        let own: Vec<String> = self.config.games.iter().map(|g| g.game.clone()).filter(|g| !known(g)).collect();
        let footer = match (&active, setup) {
            (_, Some(setup)) => format!(
                "{} {}",
                tr("Przesuwaj, dodawaj i zmieniaj karty jak zwykle - zmiany zapiszą się tylko w tym układzie.", "Move, add and edit cards as usual - changes are saved in this setup only."),
                if setup.overrides_games() {
                    tr("Działa też w grach, dopóki nie wrócisz do swojego układu.", "It also stays on in games until you go back to your layout.")
                } else {
                    tr("W grach z własnym układem włączy się układ gry.", "Games with their own layout still switch to it.")
                },
            ),
            (Some(game), None) => format!(
                "{} {}. {}",
                tr("Ten układ włącza się sam w grze", "This layout switches on by itself in"),
                game_name(game),
                tr("Miejsce kart dobraliśmy do domyślnego interfejsu gry - przesuń je, jeśli coś zasłaniają.", "Card placement follows the game's default interface - move them if they cover something."),
            ),
            (None, None) => tr(
                "Twój układ działa na pulpicie i w grach bez własnego układu.",
                "Your layout is used on the desktop and in games without their own layout.",
            )
            .to_owned(),
        };
        let mut pick = None;
        let mut changed = false;
        let mut forget = false;
        ui_kit::group(ui, pal, Some(tr("Układ kart", "Card layout")), Some(&footer), |ui| {
            ui_kit::row(ui, pal, tr("Układ", "Layout"), |ui| {
                egui::ComboBox::from_id_salt("layout_pick")
                    .width(230.0)
                    .height(480.0)
                    .selected_text(active.as_deref().map_or(mine, game_name))
                    .show_ui(ui, |ui| {
                        let heading = |ui: &mut egui::Ui, text: &str| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(text).size(12.0).color(pal.secondary));
                        };
                        if ui.selectable_label(active.is_none(), mine).clicked() {
                            pick = Some(None);
                        }
                        heading(ui, tr("Gotowe układy", "Ready setups"));
                        for preset in LayoutPreset::all() {
                            if ui.selectable_label(setup == Some(preset), preset.label()).clicked() {
                                pick = Some(Some(preset.key().to_owned()));
                            }
                        }
                        heading(ui, tr("Gry", "Games"));
                        for game in games::GAMES.iter().map(|g| g.key).chain(own.iter().map(String::as_str)) {
                            if ui.selectable_label(active.as_deref() == Some(game), game_name(game)).clicked() {
                                pick = Some(Some(game.to_owned()));
                            }
                        }
                    });
            });
            ui_kit::divider(ui, pal);
            match &active {
                None => {
                    changed |= ui_kit::row(ui, pal, tr("Osobne układy w grach", "Separate layouts in games"), |ui| {
                        ui_kit::toggle(ui, pal, &mut self.config.game_layouts)
                    })
                    .changed();
                }
                Some(key) => {
                    if let Some(setup) = setup {
                        if !setup.hint().is_empty() {
                            padded(ui, |ui| {
                                ui.label(RichText::new(setup.hint()).size(13.0).color(pal.secondary));
                            });
                            ui_kit::divider(ui, pal);
                        }
                    } else {
                        let mut used = !self.config.disabled_games.contains(key);
                        if ui_kit::row(ui, pal, tr("Używaj w tej grze", "Use in this game"), |ui| ui_kit::toggle(ui, pal, &mut used)).changed() {
                            self.config.disabled_games.retain(|g| g != key);
                            if !used {
                                self.config.disabled_games.push(key.clone());
                            }
                            changed = true;
                        }
                        ui_kit::divider(ui, pal);
                    }
                    if ui_kit::action_row(ui, pal, tr("‹  Wróć do mojego układu", "‹  Back to my layout"), pal.accent).clicked() {
                        pick = Some(None);
                    }
                    let template = self.config.has_template();
                    if !template || self.config.is_customised() {
                        ui_kit::divider(ui, pal);
                        let text = if template {
                            tr("Cofnij wszystkie zmiany w tym układzie", "Discard all changes to this layout")
                        } else {
                            tr("Usuń układ tej gry", "Delete this game's layout")
                        };
                        forget = ui_kit::action_row(ui, pal, text, pal.destructive).clicked();
                    }
                }
            }
            if let Some(exe) = &new_game {
                ui_kit::divider(ui, pal);
                let text = format!("+  {} {}", tr("Dodaj układ dla", "Add a layout for"), game_name(exe));
                if ui_kit::action_row(ui, pal, &text, pal.accent).clicked() {
                    pick = Some(Some(exe.clone()));
                }
            }
        });
        if forget {
            let template = self.config.has_template();
            if let Some(key) = self.config.forget_active_game() {
                self.settings.history = Default::default();
                // Uklad z szablonu wraca od razu do wersji z programu, wlasna gra znika z listy.
                pick = Some(template.then_some(key));
            }
        }
        if let Some(pick) = pick {
            match pick.as_deref().map(LayoutPreset::by_key) {
                Some(None) => {
                    // Uklad do testow wygrywa z grami - wybor gry go konczy, inaczej wrocilby po zamknieciu okna.
                    if LayoutPreset::by_key(&self.config.setup).is_some_and(LayoutPreset::overrides_games) {
                        self.config.setup.clear();
                    }
                    self.show_layout(&ctx, pick.as_deref());
                    self.settings.layout_pick = Some(pick);
                    changed = true;
                }
                setup => self.choose_setup(&ctx, setup.flatten()),
            }
        }
        if changed {
            self.mark_dirty();
        }
    }

    fn quick_cards(&mut self, ui: &mut egui::Ui, pal: &Palette, actions: &mut Vec<WidgetAction>) {
        let footer = tr("Przeciągnij kafelek na ekran albo kliknij.", "Drag a tile onto the screen or click it.");
        ui_kit::group(ui, pal, Some(tr("Dodaj kartę", "Add a card")), Some(footer), |ui| {
            padded(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                let width = (ui.available_width() - 8.0) * 0.5;
                for pair in QUICK_CARDS.chunks(2) {
                    ui.horizontal(|ui| {
                        for &metric in pair {
                            let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click_and_drag());
                            paint_tile(ui.painter(), pal, rect, metric, response.hovered());
                            let response = response.on_hover_cursor(CursorIcon::Grab).on_hover_text(metric.label());
                            if response.drag_started()
                                && let Some(pointer) = response.interact_pointer_pos()
                            {
                                self.start_new_card_drag(metric, pointer);
                            }
                            if response.clicked() {
                                actions.push(WidgetAction::Add(metric, WidgetKind::Graph));
                            }
                        }
                    });
                }
            });
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Więcej metryk i typów kart…", "More metrics and card types…"), pal.accent).clicked() {
                self.settings.open_sheet(Sheet::AddWidget);
            }
        });
    }

    /// Karty pogrupowane wedlug miejsca na ekranie.
    fn card_list(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let mut select = None;
        let mut select_group = None;
        for anchor in Anchor::EDGES.into_iter().chain([Anchor::Free]) {
            let cards: Vec<&WidgetConfig> = self.config.widgets.iter().filter(|w| w.anchor == anchor).collect();
            if cards.is_empty() {
                continue;
            }
            let title = if anchor == Anchor::Free { tr("Karty ustawione dowolnie", "Freely placed cards") } else { anchor.label() };
            ui_kit::group(ui, pal, Some(title), None, |ui| {
                for widget in cards {
                    if card_row(ui, pal, widget).clicked() {
                        select = Some(widget.id);
                    }
                    ui_kit::divider(ui, pal);
                }
                let text = if anchor == Anchor::Free {
                    tr("Przyklej do krawędzi", "Attach to edges")
                } else {
                    tr("Ustawienia grupy", "Group settings")
                };
                if ui_kit::action_row(ui, pal, text, pal.accent).clicked() {
                    select_group = Some(anchor);
                }
            });
        }
        if let Some(id) = select {
            self.settings.select_card(id);
        }
        match select_group {
            Some(Anchor::Free) => {
                groups::adopt_free(&mut self.config, self.screen);
                self.mark_dirty();
            }
            Some(anchor) => self.settings.select_group(anchor),
            None => {}
        }
    }

    fn group_panel(&mut self, ui: &mut egui::Ui, pal: &Palette, anchor: Anchor) {
        ui_kit::large_title(ui, pal, anchor.label());
        ui.add_space(8.0);
        let mut style = self.config.group_style(anchor);
        ui_kit::group(ui, pal, Some(tr("Układanie kart", "Arrangement")), None, |ui| {
            padded(ui, |ui| {
                let options = [
                    (GroupDirection::Column, tr("Kolumna", "Column")),
                    (GroupDirection::Row, tr("Rząd", "Row")),
                    (GroupDirection::Grid, tr("Siatka", "Grid")),
                ];
                ui_kit::segmented(ui, pal, &mut style.direction, &options);
            });
            if style.direction == GroupDirection::Grid {
                ui_kit::divider(ui, pal);
                ui_kit::row(ui, pal, tr("Kolumny", "Columns"), |ui| {
                    ui.add(egui::Slider::new(&mut style.columns, GroupStyle::COLUMNS.0..=GroupStyle::COLUMNS.1));
                });
            }
            ui_kit::divider(ui, pal);
            ui_kit::row(ui, pal, tr("Odstęp", "Gap"), |ui| {
                ui.add(egui::Slider::new(&mut style.gap, GroupStyle::GAP.0..=GroupStyle::GAP.1).step_by(1.0).suffix(" pt"));
            });
        });
        if style != self.config.group_style(anchor) {
            self.config.set_group_style(anchor, style);
            self.mark_dirty();
        }

        let mut target = anchor;
        let footer = tr("Na zajętym miejscu karty dołączą do tamtejszej grupy.", "In an occupied place the cards join the group there.");
        ui_kit::group(ui, pal, Some(tr("Miejsce na ekranie", "Place on screen")), Some(footer), |ui| {
            padded(ui, |ui| {
                anchor_picker(ui, pal, &mut target, false);
            });
        });

        let mut select = None;
        ui_kit::group(ui, pal, Some(tr("Karty", "Cards")), None, |ui| {
            for (i, widget) in self.config.widgets.iter().filter(|w| w.anchor == anchor).enumerate() {
                if i > 0 {
                    ui_kit::divider(ui, pal);
                }
                if card_row(ui, pal, widget).clicked() {
                    select = Some(widget.id);
                }
            }
        });
        ui_kit::group(ui, pal, None, None, |ui| {
            if ui_kit::action_row(ui, pal, tr("Usuń grupę z kartami", "Delete group with its cards"), pal.destructive).clicked() {
                self.delete_group(anchor);
            }
        });
        if target != anchor {
            groups::move_group(&mut self.config, anchor, target);
            self.settings.select_group(target);
            self.mark_dirty();
        }
        if let Some(id) = select {
            self.settings.select_card(id);
        }
    }

    pub(super) fn delete_group(&mut self, anchor: Anchor) {
        self.config.widgets.retain(|w| w.anchor != anchor);
        self.settings.deselect();
        self.mark_dirty();
    }

    fn recording_group(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let recording = self.sensors.recorder.status();
        let footer = format!(
            "{}  ·  {}",
            tr("Raport HTML z wykresami i pliki CSV", "HTML report with charts and CSV files"),
            hotkey_parts(&self.config.record_hotkey).join("+")
        );
        ui_kit::group(ui, pal, Some(tr("Nagrywanie", "Recording")), Some(&footer), |ui| {
            let (text, color) = match recording {
                Status::Idle => (tr("Nagrywaj sesję", "Record session").to_owned(), pal.accent),
                Status::Recording(s) => {
                    (format!("{}  ·  {}", tr("Zakończ nagrywanie", "Stop recording"), recording::clock_text(s)), pal.destructive)
                }
                Status::Saving => (tr("Zapisywanie raportu…", "Saving report…").to_owned(), pal.secondary),
            };
            if ui_kit::action_row(ui, pal, &text, color).clicked() {
                self.toggle_recording();
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Otwórz ostatni raport", "Open last report"), pal.accent).clicked() {
                self.open_last_report();
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Porównaj dwa nagrania…", "Compare two recordings…"), pal.accent).clicked() {
                self.settings.open_sheet(Sheet::Compare);
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Folder nagrań", "Recordings folder"), pal.accent).clicked() {
                let dir = recording::folder();
                // Explorer dla nieistniejacego katalogu otwiera Dokumenty.
                if let Err(err) = std::fs::create_dir_all(&dir).and_then(|()| recording::open(&dir)) {
                    self.folder_error(&err);
                }
            }
        });
    }

    fn settings_group(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let issues = self.sensors.lock().issues.len();
        let mut open = None;
        ui_kit::group(ui, pal, Some(tr("Ustawienia", "Settings")), None, |ui| {
            if ui_kit::nav_row(ui, pal, Leading::Glyph(Color32::from_rgb(142, 142, 150), crate::icons::GEAR), tr("Ogólne", "General"), "", false).clicked() {
                open = Some(Sheet::General);
            }
            ui_kit::divider(ui, pal);
            let detail = match issues {
                0 => tr("Wszystko działa", "All good").to_owned(),
                1 => "1 problem".to_owned(),
                n => format!("{n} {}", tr("problemy", "problems")),
            };
            let leading = Leading::Icon(Color32::from_rgb(255, 149, 0), WidgetIcon::Thermometer);
            if ui_kit::nav_row(ui, pal, leading, tr("Czujniki", "Sensors"), &detail, false).clicked() {
                open = Some(Sheet::Sensors);
            }
        });
        ui_kit::group(ui, pal, None, None, |ui| {
            if ui_kit::action_row(ui, pal, tr("Przewodnik po programie", "Program guide"), pal.accent).clicked() {
                self.start_guide();
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Co nowego w programie", "What's new"), pal.accent).clicked() {
                open = Some(Sheet::WhatsNew(false));
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Folder konfiguracji", "Config folder"), pal.accent).clicked()
                && let Err(err) = std::process::Command::new("explorer").arg(config::config_dir()).spawn()
            {
                self.folder_error(&err);
            }
            ui_kit::divider(ui, pal);
            if ui_kit::action_row(ui, pal, tr("Zamknij program", "Quit"), pal.destructive).clicked() {
                let ctx = ui.ctx().clone();
                self.quit(&ctx);
            }
        });
        if let Some(sheet) = open {
            self.settings.open_sheet(sheet);
        }
    }

    fn folder_error(&mut self, err: &std::io::Error) {
        self.status = Some((format!("{} {err}", tr("Nie można otworzyć folderu:", "Can't open the folder:")), true));
    }
}

fn paint_tile(painter: &egui::Painter, pal: &Palette, rect: Rect, metric: Metric, hovered: bool) {
    let [r, g, b] = default_accent(metric);
    let fill = if hovered { pal.control_track } else { pal.control_track.gamma_multiply(0.6) };
    painter.rect_filled(rect, CornerRadius::same(9), fill);
    let icon = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(18.0));
    let color = Color32::from_rgb(r, g, b);
    // Jasny motyw: jasne akcenty bylyby nieczytelne wprost na tle, wiec ikona stoi na ich kafelku.
    painter.rect_filled(icon.expand(4.0), CornerRadius::same(6), color);
    if metric == Metric::Status {
        painter.text(icon.center(), Align2::CENTER_CENTER, crate::icons::CHECK, FontId::new(16.0, crate::icons::icon_family()), Color32::WHITE);
    } else {
        widgets::paint_icon(painter, icon, default_icon(metric), Color32::WHITE);
    }
    painter.text(pos2(icon.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, metric.short_label(), FontId::proportional(13.5), pal.label);
}

//! Przewodnik po programie: pokazywany raz, przy pierwszym otwarciu okna konfiguracji
//! (`Config::guide_seen`), i na zyczenie z panelu bocznego.
//!
//! Kazdy krok przyciemnia okno poza omawiana czescia i pokazuje karte z opisem. Krok "Gotowe uklady"
//! od razu wlacza wybrany uklad.

use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Order, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

use super::app::OverlayApp;
use super::hotkey::hotkey_parts;
use super::ui_kit::{self, Palette};
use crate::config::LayoutPreset;
use crate::i18n::tr;

const CARD_WIDTH: f32 = 430.0;
const MARGIN: f32 = 16.0;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Welcome,
    Screen,
    Drag,
    Panel,
    Setups,
    Games,
    InGame,
}

const STEPS: [Step; 7] = [Step::Welcome, Step::Screen, Step::Drag, Step::Panel, Step::Setups, Step::Games, Step::InGame];

impl Step {
    fn title(self) -> &'static str {
        match self {
            Step::Welcome => tr("Witaj w ArtVitals", "Welcome to ArtVitals"),
            Step::Screen => tr("To podgląd Twojego ekranu", "This is a preview of your screen"),
            Step::Drag => tr("Przeciągnij kartę tam, gdzie ma być", "Drag a card where you want it"),
            Step::Panel => tr("Tu dodajesz i ustawiasz karty", "Add and edit cards here"),
            Step::Setups => tr("Zacznij od gotowego układu", "Start with a ready setup"),
            Step::Games => tr("Każda gra może mieć własny układ", "Every game can have its own layout"),
            Step::InGame => tr("Zanim włączysz grę", "Before you start a game"),
        }
    }

    fn text(self) -> &'static str {
        match self {
            Step::Welcome => tr(
                "Program pokazuje nad grą FPS, temperatury, obciążenie i inne odczyty z komputera. Każdy odczyt to karta. Ten przewodnik w minutę pokaże, jak je ustawić.",
                "The program shows FPS, temperatures, load and other readings on top of your game. Each reading is a card. This guide shows how to set them up in a minute.",
            ),
            Step::Screen => tr(
                "Karta w rogu tego monitora będzie w tym samym rogu prawdziwego ekranu. Zmiany widać w grze od razu, nic nie trzeba zapisywać. W menu „Tło” wstawisz zrzut z gry, żeby zobaczyć, co karta zasłania.",
                "A card in a corner of this monitor will be in the same corner of your real screen. Changes show up in game right away, there is nothing to save. Use the \"Background\" menu to add a game screenshot and see what a card covers.",
            ),
            Step::Drag => tr(
                "Karty upuszczone przy tym samym rogu lub krawędzi układają się same w grupę. Całą grupę przeniesiesz za podpis pod nią. Róg karty zmienia jej rozmiar, a Ctrl+Z cofa każdą zmianę. Z klawiszem Alt położysz kartę w dowolnym miejscu.",
                "Cards dropped at the same corner or edge arrange themselves into a group. Move the whole group by the label next to it. A card's corner resizes it, and Ctrl+Z undoes any change. Hold Alt to place a card anywhere.",
            ),
            Step::Panel => tr(
                "Przeciągnij kafelek na ekran albo go kliknij, żeby dodać kartę. Kliknięcie karty otwiera tu jej ustawienia: co pokazuje, jak wygląda i od jakiej wartości zmienia kolor na żółty i czerwony.",
                "Drag a tile onto the screen or click it to add a card. Clicking a card opens its settings here: what it shows, how it looks and at which values it turns yellow and red.",
            ),
            Step::Setups => tr(
                "Wybierz, co chcesz teraz sprawdzić. Każdy układ możesz potem zmienić po swojemu. Twoje karty zostają w „Mój układ”, a przełączasz je w polu „Układ” w panelu po prawej.",
                "Choose what you want to check now. You can edit any setup later. Your own cards stay in \"My layout\" - switch between them with the \"Layout\" field in the panel on the right.",
            ),
            Step::Games => tr(
                "Popularne gry e-sportowe, na przykład CS2, VALORANT, LoL i Fortnite, mają gotowe układy, które włączają się same. Karta „Status” mówi jednym słowem, czy wszystko działa, a karty stoją tak, żeby nie zasłaniać minimapy i amunicji. Układ każdej gry zmienisz w polu „Układ”, a automat wyłączysz przełącznikiem pod nim.",
                "Popular esports games such as CS2, VALORANT, LoL and Fortnite have ready layouts that switch on by themselves. The \"Status\" card tells you at a glance whether everything is fine, and cards are placed to keep the minimap and ammo visible. Edit any game's layout with the \"Layout\" field, and turn the switching off with the toggle below it.",
            ),
            Step::InGame => tr(
                "Ustaw w grze tryb okna bez ramki (Borderless), bo pełny ekran na wyłączność zasłania overlay. FPS, temperatura CPU i wentylatory płyty wymagają uruchomienia programu jako administrator.",
                "Set the game to borderless window mode, because exclusive fullscreen covers the overlay. FPS, CPU temperature and motherboard fans require running the program as administrator.",
            ),
        }
    }
}

impl OverlayApp {
    pub(super) fn start_guide(&mut self) {
        self.settings.deselect();
        self.settings.guide = Some(0);
    }

    fn finish_guide(&mut self) {
        self.settings.guide = None;
        if !self.config.guide_seen {
            self.config.guide_seen = true;
            self.config.last_version = crate::VERSION.to_owned();
            self.mark_dirty();
        }
    }

    pub(super) fn guide_ui(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(index) = self.settings.guide else { return };
        let step = STEPS[index.min(STEPS.len() - 1)];
        let window = ctx.content_rect();
        let focus = match step {
            Step::Screen | Step::Drag => self.settings.monitor_rect.map(|r| r.expand(6.0)),
            Step::Panel | Step::Games => self.settings.sidebar_rect,
            _ => None,
        };

        // Przyciemnienie blokuje klikniecia w okno pod przewodnikiem.
        egui::Area::new(Id::unique("guide_dim")).order(Order::Foreground).fixed_pos(window.min).show(ctx, |ui| {
            ui.allocate_rect(window, Sense::click_and_drag());
            let dim = Color32::from_black_alpha(if focus.is_some() { 150 } else { 175 });
            let hole = focus.unwrap_or(Rect::from_min_size(window.min, vec2(0.0, 0.0)));
            for part in [
                Rect::from_min_max(window.min, pos2(window.right(), hole.top())),
                Rect::from_min_max(pos2(window.left(), hole.bottom()), window.max),
                Rect::from_min_max(pos2(window.left(), hole.top()), hole.left_bottom()),
                Rect::from_min_max(hole.right_top(), pos2(window.right(), hole.bottom())),
            ] {
                ui.painter().rect_filled(part, 0.0, dim);
            }
            if focus.is_some() {
                ui.painter().rect_stroke(hole.shrink(1.0), 14.0, Stroke::new(2.5, pal.accent), StrokeKind::Inside);
            }
        });

        // Karta obok omawianej czesci: przy panelu po jego lewej, na srodku monitora (karty stoja przy krawedziach).
        let (pivot, at) = match step {
            Step::Screen | Step::Drag => {
                let monitor = self.settings.monitor_rect.unwrap_or(window);
                (Align2::CENTER_CENTER, monitor.center())
            }
            Step::Panel | Step::Games => {
                let panel = self.settings.sidebar_rect.unwrap_or(window);
                (Align2::RIGHT_CENTER, pos2(panel.left() - MARGIN, window.center().y))
            }
            _ => (Align2::CENTER_CENTER, window.center()),
        };
        let mut go = None;
        let mut preset = None;
        // Osobne id kroku - egui zapamietuje rozmiar obszaru, a kroki maja rozna wysokosc.
        egui::Area::new(Id::unique(("guide_card", index))).order(Order::Tooltip).pivot(pivot).fixed_pos(at).show(ctx, |ui| {
            ui_kit::sheet_frame(pal).show(ui, |ui| {
                ui.set_width(CARD_WIDTH);
                ui.label(RichText::new(format!("{} / {}", index + 1, STEPS.len())).size(12.0).color(pal.secondary));
                ui.label(RichText::new(step.title()).size(21.0).strong().color(pal.label));
                ui.add_space(4.0);
                ui.label(RichText::new(step.text()).size(14.5).color(pal.label));
                ui.add_space(10.0);
                match step {
                    Step::Setups => preset = self.setup_buttons(ui, pal),
                    Step::InGame => self.hotkey_list(ui, pal),
                    _ => {}
                }
                ui.horizontal(|ui| {
                    if index > 0 && ui.button(tr("Wstecz", "Back")).clicked() {
                        go = Some(index - 1);
                    }
                    let last = index + 1 == STEPS.len();
                    if !last && ui.button(RichText::new(tr("Pomiń", "Skip")).color(pal.secondary)).clicked() {
                        go = Some(STEPS.len());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let text = if last { tr("Zaczynamy", "Get started") } else { tr("Dalej", "Next") };
                        let button = egui::Button::new(RichText::new(text).size(15.0).color(Color32::WHITE)).fill(pal.accent);
                        if ui.add(button.min_size(vec2(110.0, 32.0))).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            go = Some(index + 1);
                        }
                    });
                });
            });
        });
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                go = Some(STEPS.len());
            } else if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Enter) {
                go = go.or(Some(index + 1));
            } else if i.key_pressed(Key::ArrowLeft) {
                go = go.or(Some(index.saturating_sub(1)));
            }
        });
        if let Some(preset) = preset {
            self.choose_setup(ctx, preset);
        }
        match go {
            Some(next) if next >= STEPS.len() => self.finish_guide(),
            Some(next) => self.settings.guide = Some(next),
            None => {}
        }
    }

    fn setup_buttons(&self, ui: &mut egui::Ui, pal: &Palette) -> Option<Option<LayoutPreset>> {
        let mut clicked = None;
        ui_kit::group(ui, pal, None, None, |ui| {
            for (i, preset) in std::iter::once(None).chain(LayoutPreset::all().map(Some)).enumerate() {
                if i > 0 {
                    ui_kit::divider(ui, pal);
                }
                let chosen = self.config.active_game() == preset.map(LayoutPreset::key);
                let label = preset.map_or(tr("Mój układ", "My layout"), LayoutPreset::label);
                let text = if chosen { format!("{}  {label}", crate::icons::CHECK) } else { label.to_owned() };
                if ui_kit::action_row(ui, pal, &text, if chosen { pal.accent } else { pal.label }).clicked() {
                    clicked = Some(preset);
                }
            }
        });
        clicked
    }

    fn hotkey_list(&self, ui: &mut egui::Ui, pal: &Palette) {
        ui_kit::group(ui, pal, None, None, |ui| {
            for (i, (label, hotkey)) in [
                (tr("Pokaż / ukryj overlay", "Show / hide overlay"), &self.config.overlay_hotkey),
                (tr("Otwórz to okno", "Open this window"), &self.config.settings_hotkey),
                (tr("Nagraj sesję do raportu", "Record a session report"), &self.config.record_hotkey),
            ]
            .into_iter()
            .enumerate()
            {
                if i > 0 {
                    ui_kit::divider(ui, pal);
                }
                ui_kit::row(ui, pal, label, |ui| {
                    ui.label(RichText::new(hotkey_parts(hotkey).join(" + ")).strong().color(pal.accent));
                });
            }
        });
    }
}

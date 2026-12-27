# AI_CONTEXT - ArtVitals

Kontekst dla asystentów AI (i ludzi) pracujących nad kodem. Opis funkcji i plan: [README.md](README.md),
historia zmian: [CHANGELOG.md](CHANGELOG.md).

## Projekt w jednym akapicie

Rust, Windows. Przezroczysty overlay (eframe 0.37, renderer **glow**) nad grą w trybie Borderless,
zawsze click-through; konfiguracja w osobnym oknie (drugi viewport egui, tryb immediate).
Czujniki własne, bez zewnętrznych programów: PDH, PawnIO (MSR Intel), NVML + NVAPI, ETW (FPS),
GlobalMemoryStatusEx (RAM), PDH `PhysicalDisk(*)` (dyski), `GetIfTable2` (sieć).
Wybrany dysk / karta sieciowa (`Config::disk`, `network_adapter`, pusty = suma) idą do wątku
czujników przez `SensorTiming`; listy do wyboru publikuje wątek w `SensorData::disks` / `net_adapters`.

Powiększenie tekstu (`font_boost`): globalna skala tekstu w `config::text_scale()` (atomik, bo rozmiary
kart liczone są w wielu miejscach bez `Config`). Ustawiana tylko przez `Config::sanitize` i
`Config::set_font_boost` (ta druga przelicza rozmiary kart); w testach zawsze 1.0. W `widgets.rs`
`scale` = geometria, `text` = czcionki i wiersze z tekstem; domyślne rozmiary kart w
`WidgetKind::default_size_at` dzielą się na część stałą i tekstową - przy zmianie układu karty
aktualizować obie.
Tłumaczenia (`i18n.rs`): każdy napis widoczny dla użytkownika piszemy w miejscu użycia jako
`tr("polski", "English")` (zwraca `&'static str`); teksty dynamiczne - `tr` na kawałkach albo
szablonie, np. `format!("{} {err}", tr("Błąd w config.toml:", "Error in config.toml:"))`.
Bieżący język jest globalny (atomik jak `text_scale`), ustawia go `Config::sanitize` /
`Config::apply_language` (pole `language`: auto/pl/en; auto = `GetUserDefaultUILanguage`).
W testach język jest osobny dla każdego wątku (domyślnie PL). Logów (`log::`) nie tłumaczymy.
Menu zasobnika odświeża napisy w `Tray::sync_language`; komunikaty czujników powstają przy
starcie programu (zmiana języka obejmie je po restarcie).
Pasek kompaktowy (`WidgetKind::Strip`): wyjątek od skalowania - własna czcionka `StripStyle::font_size`
(bez `text_scale`), wysokość zawsze `config::strip_height(font)`, minimalny rozmiar z `WidgetKind::min_size`
(nie `MIN_WIDGET_SIZE`). Jako jedyny łączy metryki różnych podzespołów (`accepts_extra`). Zawartość to lista
`StripItem` (rozmiary jako ułamek czcionki) - ta sama do rysowania i do `strip_fit_width`; szerokość
dopasowuje `OverlayApp::fit_strip` (po zmianie zawartości w oknie karty i po `SetKind`/`SetMetric`/`Add`).
Nagrywanie (`recording/`): `Recorder` dopisuje dane w watku czujnikow (`SensorHub::record_tick`), zapis w osobnym
watku. Klatki pochodza z `FrameSource` (`FpsMonitor` albo tryb demo) i trzymaja sie PID jednej gry. Raport = szablon
`report.html` + JSON; statystyki zakresu liczy JS, wiec definicje lows musza byc takie jak w `summarize`.
Generator klatek (`frame_generation`, domyslnie wyl.): `fps::even_out_generated`, wspolne dla kart i raportu.
Dane w raporcie wstawiac tylko przez `textContent`. Test: debug + `ARTVITALS_DEMO=1` + `ARTVITALS_RECORD=<sekundy>`.
Grupy kart (`overlay/groups.rs`): karta z `anchor` != `Free` ma pozycję wyliczaną co klatkę przez `groups::arrange`,
a kolejność w grupie = kolejność w `Config::widgets`. Podgląd (`overlay/canvas.rs`) skraca puste miejsce przez `ScreenMap`,
więc piksele przeliczać tylko przez `Geometry`. Przeciąganie prowadzi globalny stan myszy, nie odpowiedź kontrolki.
Limit GPU (`Metric::GpuLimit`, wartość = numer `GpuLimit`): metryka-słowo (`Metric::is_state`) - bez wykresu, średniej
i animacji. NVAPI PerfPoliciesGetStatus, zapasowo NVML, Intel z flag IGCL, AMD brak. Sterownik zgłasza „bezczynność” także
przy 100% obciążenia na maksymalnym zegarze, stąd `limit_at_load`. Na RTX 4070 Ti potwierdzone: moc i brak limitu.
Porównanie nagrań (`recording/compare.rs` + `compare.html`) czyta JSON z gotowych raportów - format danych w `report.rs`
musi zostać zgodny wstecz, a definicje statystyk w obu szablonach takie same.
Skrót układów: `Config::next_layout` (automatyczny → własny w grze → `layout_cycle`). Nowe wersje: `update.rs` (WinHTTP,
tylko nagłówek `Location`). Przy wydaniu z nowymi funkcjami dopisz wpis PL/EN w `whats_new.rs` - okno „Co nowego”.

Układy gier (`games.rs`, `Config::show_layout`): `Config::widgets`/`groups` to zawsze układ POKAZYWANY; układ główny czeka
wtedy w `Config::active` (poza plikiem), a `to_toml` przed zapisem wraca do głównego. Nietknięty szablon nie trafia do pliku
(`mark_pristine`), więc poprawki szablonów dochodzą do użytkowników. Przełącza `app.rs::follow_running_game`.
Gotowe układy (`LayoutPreset`, klucz `setup:*`) korzystają z tego samego mechanizmu i też są zapisywane w `Config::games`;
wybrany trzyma `Config::setup`, a pierwszeństwo przed grą rozstrzyga `Config::wanted_layout`.
Karta "Status" (`health.rs`): `Metric::Status` pasuje tylko do `WidgetKind::Status`, nie może być metryką dodatkową.
Cofanie (`overlay/history.rs`) porównuje układ po zakończonym ruchu - kontrolki niczego nie zgłaszają. Zmiana układu
zeruje historię.
Wersja w exe: `build.rs` sam zapisuje zasób VERSIONINFO do `.res` (bez `rc.exe` i bez dodatkowego crate'a).
Konfiguracja: `%APPDATA%\ArtVitals\config.toml` (dawniej `CraftGamingBoard` - migracja w `config.rs`).

## Konwencje (obowiązkowe)

- Nazwy w kodzie po angielsku, **komentarze i dokumentacja po polsku**, komentarze tylko przy
  nieoczywistym "dlaczego". Każdy plik zaczyna się nagłówkiem `//!` (co robi, zależności, założenia).
- Zmiany minimalne, bez usuwania istniejących funkcji. Przy zmianie wielu plików - najpierw plan.
- **Nowe zależności (crate'y, pliki binarne) tylko po zgodzie właściciela.** Nowe moduły (features)
  istniejącego crate'a `windows` są OK.
- Nie zgadywać API: sprawdzać źródła crate'ów w `~/.cargo/registry/src/...` (wersje z `Cargo.lock`).
  Nieudokumentowane API (NVAPI, ETW) - tylko na podstawie źródeł LHM/PresentMon, z odnośnikiem w komentarzu.
- Logger (`log::info!` itp.), nie `println!`. Błędy czujników - do `SensorData::issues`, program działa dalej.
- Przed zakończeniem: `cargo clippy --all-targets` bez ostrzeżeń i `cargo test`.
- W UI i kodzie **bez odniesień do systemów/stylistyki Apple** (styl "grupowanych list" opisujemy neutralnie).
- Commit/push tylko na wyraźną prośbę. Gałąź `main`, wersje oznaczane tagami `vX.Y.Z`,
  każda zmiana funkcjonalna = wpis w `CHANGELOG.md` + podbicie wersji w `Cargo.toml` (semver).

## Pułapki, które już kosztowały czas

- **Czarny ekran** (po wyjściu z gry, Alt+Tab): overlay pokrywający DOKŁADNIE cały monitor był brany za
  aplikację pełnoekranową (independent flip) i tracił przezroczystość - okno jest o 1 pt niższe (`app.rs::fit_window`).

- **Zegar ETW**: bez `PROCESS_TRACE_MODE_RAW_TIMESTAMP` znaczniki zdarzeń są w FILETIME, nie w QPC (mimo
  `ClientContext = 1`). Same czasy klatek wychodziły dobrze, ale porównania z "teraz" nie - raport miał 426 lat.
- **Overlay pod grą** (The Outer Worlds 2): okno miało `WS_EX_TOPMOST`, a leżało pod zwykłymi oknami -
  sam styl nic nie mówi, liczy się kolejność okien. Pilnuje jej `win32::keep_on_top` (z `app.rs`).
- **Overlay niewidoczny**: winit przy click-through dodaje `WS_EX_LAYERED` bez `SetLayeredWindowAttributes`
  - naprawiane w `overlay/win32.rs::fix_overlay_window` (szukanie okna po tytule + PID).
- **Szara ramka wokół ekranu**: obwódka/cień DWM Windows 11 - wyłączane atrybutami DWM w tym samym miejscu.
- **Szara linia 1 px u góry ekranu**: winit (okno bez ramki z cieniem) w `WM_NCCALCSIZE` przesuwa obszar
  klienta o 1 px - przejmujemy ten komunikat przez `SetWindowSubclass` (`win32::remove_top_border`).
- **CPU przy otwartym oknie konfiguracji**: wbudowane animacje egui przerysowują z częstotliwością monitora
  i to w obu oknach. Wartości kart animuje własny `animated()` w `app.rs` z limitem ~30 FPS - nie wracać
  do `animate_value_with_time` dla rzeczy odświeżanych cyklicznie.
- **egui::Scene** przeciekał transformacją na overlay i rozmywał tekst - podgląd ekranu ma własny
  zoom/pan (`canvas.rs`: `PreviewView`, `Geometry`). Nie wracać do `Scene`.
- **Zrzuty viewportu immediate nie działają** w eframe 0.37 - rozmyte tło okien to zrzut GDI
  (`win32::capture_window`) + rozmycie CPU (`overlay/blur.rs`).
- Oba okna dzielą jeden `egui::Context` (animacje, id) - id widgetów przez `Id::unique` / `scope_id`.
- Okno konfiguracji: zamknięcie tylko je chowa; program żyje w zasobniku. Druga instancja
  (nazwany mutex) prosi pierwszą o otwarcie okna. Do testów obok działającej instancji:
  build **debug** + zmienna `CGB_ALLOW_MULTI=1` (w release nie działa).
- FPS przez ETW wymaga admina; sesja `ArtVitals-FrameTiming` jest zatrzymywana przy wyjściu
  i przy starcie, jeśli została po awarii.
- Sesja ETW FPS musi mieć `EVENT_TRACE_USE_MS_FLUSH_TIMER` + krótki `FlushTimer` (50 ms) - zdarzeń
  Present jest mało bajtowo, więc bez tego przychodzą paczkami co 1 s (skoki FPS, stojący wykres).
  `compute_stats` liczy okna od ostatniej klatki, nie od `now` - nie zmieniać na `now`.
- PowerShell 5.1 czyta pliki `.ps1` bez BOM jako ANSI - skrypty pomocnicze trzymać w ASCII.
- **FPS tylko dla gier** (`fps.rs::has_game_window`): z adminem ETW widzi Present każdej aplikacji
  (przeglądarka z filmem itd.). Bez filtra „okno na cały monitor” overlay mierzył przeglądarkę i bez gry
  przerysowywał się ~30 razy/s (zgłoszenie: ~160 tys. s CPU). Odświeżanie wykresu klatek co 33 ms
  tylko przy `SensorHub::set_frame_graph_wanted(true)` (ustawiane w `app.rs::ui`).
- **Autostart** (`autostart.rs`): stan tylko w Harmonogramie zadań (zadanie `ArtVitals`), nie w `config.toml`.
  Bez admina zmiana idzie przez ten sam exe uruchomiony z `runas` i `--autostart on|off` - obsługa w `main`
  PRZED blokadą instancji i loggerem (inaczej proces pomocniczy wyczyściłby `overlay.log` albo trafił na mutex).
  Do testów ręcznych: `cargo build` (clippy/test nie budują exe - stary exe odpali pełny program).
  Zadanie ma `Priority` 4 - domyślne 7 obniża też priorytet I/O i pamięci.

## Model danych

- `Metric` (`metrics.rs`) - katalog; `Device` (Cpu/Gpu/Game/...) decyduje, co można łączyć na karcie.
  `higher_is_worse()` odwraca progi dla FPS. `ALL` wyznacza indeksy w tablicach `SensorData`.
- `WidgetConfig` (`config.rs`) - karta: metryka główna, `extra: Vec<ExtraMetric>` (tryb `chart`:
  line/separate/value), typ, ikona, stopka, pozycja/rozmiar w punktach ekranu, progi.
  Wysokość karty rośnie automatycznie z dodatkami (`edit_extras`, `extra_rows_height`).
- Stare formaty w `config.toml` (`secondary`, `plot_extra`, `extra = ["..."]`) są wczytywane
  i migrowane w `Config::sanitize`.

## Testowanie UI

Brak testów UI w kodzie. Sprawdzanie: uruchomienie buildu debug, zrzuty ekranu i symulowane
kliknięcia. Wygodniej niż WinAPI: tymczasowy `egui::Plugin::input_hook`, który wstrzykuje zdarzenia myszy do viewportu
okna konfiguracji (`App::raw_input_hook` nie działa dla viewportu immediate); usunąć po teście. Nie zmieniać przy tym trwale konfiguracji użytkownika -
używać osobnego `ARTVITALS_CONFIG_DIR` z istniejącym `config.toml`, bo pusty katalog kopiuje konfigurację użytkownika.

Zrzuty do README (tylko build debug): `ARTVITALS_DEMO=1` podmienia czujniki na symulowane
odczyty (`sensors/demo.rs`), a `ARTVITALS_DOC_SHOTS=<katalog>` (`overlay/doc_shots.rs`) sam
dopasowuje paski, zrzuca overlay z alfą (`overlay.rgba`), okno konfiguracji i panel
pierwszego paska, po czym kończy program. Zawsze z osobnym `ARTVITALS_CONFIG_DIR`
i `CGB_ALLOW_MULTI=1`. Konfiguracja do zrzutów musi mieć jawne `icon`, `accent` i progi
każdej karty - brakujące pola dostają wartości domyślne obciążenia CPU. Pliki `.rgba`
(u32 LE szerokość, wysokość, potem RGBA) skleja z tłem zewnętrzny skrypt (PIL).

## Sprzęt właściciela (do weryfikacji odczytów)

ASUS TUF Z690-PLUS D4, Intel i5-14600KF, NVIDIA RTX 4070 Ti (NVAPI: hotspot = indeks 1,
pamięć = indeks 7 dla RTX 40), monitor 2560x1440.

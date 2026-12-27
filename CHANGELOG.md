# Historia zmian - ArtVitals

Wersjonowanie semantyczne (`MAJOR.MINOR.PATCH`), numer w `Cargo.toml`:
- **PATCH** - poprawki błędów bez nowych funkcji,
- **MINOR** - nowe funkcje zgodne wstecz (stary `config.toml` dalej działa),
- **MAJOR** - zmiany niezgodne wstecz (np. format konfiguracji wymagający ręcznej migracji).

Wersja jest widoczna w oknie konfiguracji (przy tytule), w podpowiedzi ikony w zasobniku
i w pierwszej linii `overlay.log` (obok exe w wersji portable albo w `%APPDATA%\ArtVitals`).

## [0.12.0] - 2026-12-27
### Dodane
- **Co ogranicza GPU** (NVIDIA, Intel): moc, temperatura, napięcie albo zapas mocy. Jako karta „Liczba” lub pasek
  kompaktowy, jako wartość na innych kartach GPU, w układach do podkręcania i undervoltingu, na karcie „Status”,
  w raporcie z nagrania i w CSV.
- **Porównanie dwóch nagrań** („Nagrywanie” → „Porównaj dwa nagrania…”): jeden plik HTML z tabelą „przed i po”, różnicami
  w procentach, FPS na wat i wspólnymi wykresami. Działa też z nagraniami ze starszych wersji.
- **Skrót do przełączania układów w grze.** Domyślnie wyłączony, ustawia się go w Ogólnych. Tam też wybiera się, które
  układy przełącza, i włącza wykrywanie gry.
- **Sprawdzanie nowych wersji**, domyślnie wyłączone. Raz na dobę pyta GitHuba o numer wersji i pokazuje link,
  niczego nie pobiera.
- **Okno „Co nowego”** po aktualizacji programu; później dostępne z panelu bocznego.
- Nowe pola w `config.toml`: `layout_hotkey`, `layout_cycle`, `check_updates`, `last_version`.
### Poprawione
- Przełączniki segmentowe w Ogólnych (długość nagrania, motyw, język) miały wspólne identyfikatory.
- Długi tytuł karty z polskimi literami (ponad 64 bajty) wyłączał program, także przy każdym następnym starcie.
- Nieczytelny `config.toml` (np. zapisany jako UTF-16) był zastępowany domyślnym bez kopii. Teraz zostaje
  `config.toml.broken`, a pliku, którego nie da się odczytać, program przy starcie nie nadpisuje.
- Konfiguracja jest zapisywana na dysk przed podmianą pliku - zawieszenie komputera nie powinno zostawić pustego.
- Ponowny wybór zapisanego już tła podglądu (albo nieudany wybór pliku) kasował to tło.
- „Anuluj” w Ogólnych po zamianie dwóch skrótów miejscami nie przywracało ich w systemie.
- Po długim działaniu programu nowa gra mogła dostać nazwę innej, już zamkniętej.

## [0.11.1] - 2026-12-27
### Zmienione
- Gotowe układy są na liście rozwijanej „Układ”, razem z układami gier. Wybrany zostaje po restarcie programu.
  Układy do testów (wydajność, podkręcanie, undervolting, RAM) działają też w grach, które mają własny układ.
- Gotowy układ można dowolnie zmieniać. Zmiany zapisują się tylko w nim, a jednym przyciskiem wraca się do oryginału.
- Nowe pole w `config.toml`: `setup`.
### Poprawione
- Wybranie gotowego układu nadpisywało własne karty, a po restarcie nie dało się ich odzyskać. Teraz zostają
  w „Mój układ” i wraca się do nich z listy albo przyciskiem „Wróć do mojego układu”.

## [0.11.0] - 2026-12-27
### Dodane
- **Układy kart dla gier.** 32 gry e-sportowe (m.in. CS2, VALORANT, League of Legends, Dota 2, Fortnite, Apex Legends,
  Overwatch 2, Rainbow Six Siege, PUBG, Call of Duty, Rocket League, EA SPORTS FC, Street Fighter 6, TEKKEN 8) mają gotowy
  układ, który włącza się po uruchomieniu gry i znika po jej zamknięciu. Miejsce kart dobrane do domyślnego interfejsu
  gry. Każdy układ można zmienić, wyłączyć albo przywrócić, a działającej grze spoza listy dodać własny.
  Wykrywanie gry nie wymaga administratora.
- **Karta „Status”**: „Wszystko OK” albo najważniejszy problem (temperatury, VRAM, RAM, zacięcia, błędy sprzętowe),
  a pod nim to, co ogranicza FPS.
- **Gotowe układy** z podpowiedzią, na co patrzeć: wydajność gry, podkręcanie i undervolting karty graficznej, podkręcanie
  i undervolting procesora, test podkręconego RAM-u oraz trzy codzienne (minimalny, kolumna, pełny).
- **Przewodnik** przy pierwszym otwarciu okna konfiguracji; później w panelu: „Przewodnik po programie”.
- **Grupy kart**: karta upuszczona w rogu albo przy krawędzi dołącza do tamtejszej grupy, która sama się układa
  (kolumna, rząd, siatka) i trzyma krawędzi po zmianie rozdzielczości. Alt albo środek ekranu = dowolne miejsce.
- Cofanie i ponawianie zmian kart (`Ctrl+Z`, `Ctrl+Y`), kafelki nowych kart do przeciągnięcia na ekran.
- Nowe metryki: napięcie GPU, napięcie CPU (VID, tylko Intel, wymaga PawnIO i administratora) i licznik błędów
  sprzętowych WHEA od startu programu. Są też w raporcie z nagrania.
- Informacje o wersji w pliku exe (Właściwości → Szczegóły).
- Nowe pola w `config.toml`: `groups`, `group_margin`, `preview_compact`, `guide_seen`, `game_layouts`, `disabled_games`,
  `games` oraz `anchor` karty. Karty ze starszych plików zostają tam, gdzie były.
### Zmienione
- Podgląd wygląda jak monitor: ramka, podstawka, podpis z rozdzielczością i tapeta pulpitu w tle. „Duże karty” skraca puste
  miejsce, żeby karty były czytelne.
- Ustawienia karty są w panelu bocznym zamiast w wyskakującym oknie. „Anuluj” zastępuje cofanie.
- Podczas przeciągania przyciąganie wyłącza Shift (wcześniej Alt).
- Obciążenie GPU jako dodatkowa metryka nie zmienia koloru - wysokie obciążenie w grze to normalna praca.
- Znacznik `REC` schodzi pod karty stojące na środku górnej krawędzi.

## [0.10.0] - 2026-12-22
### Dodane
- **Nagrywanie sesji z raportem HTML.** Start i stop skrótem `Ctrl+Shift+F9` (do zmiany w „Ogólne”), z menu
  zasobnika albo z okna konfiguracji. Na górze ekranu widać znacznik `REC` z czasem, a po zapisie krótkie
  podsumowanie. Raport to jeden plik działający offline: średni FPS i lows, wykres FPS i każdej klatki,
  histogram, zacięcia, obciążenie, temperatury, moc, zegary, pamięć, dysk, sieć, wnioski i tabele.
  Zaznaczenie fragmentu przelicza całą stronę. Jasny i ciemny motyw, wydruk do PDF.
- Obok raportu pliki CSV: metryki co odczyt, każda klatka (`-frames.csv`) i wspólny `summary.csv`.
  Każda sesja ma własny folder `recordings\<gra>-<data>_<godzina>` obok `config.toml`.
- „Ogólne → Długość nagrania”: automatyczny koniec po 30 s, 1, 2 albo 5 min. Bez limitu nagranie kończy
  skrót albo zamknięcie gry; przy zamykaniu ArtVitals trwające nagranie jest zapisywane.
- „Ogólne → Generator klatek” (domyślnie wyłączone): dla gier z DLSS / FSR Frame Generation. Klatki, które
  przychodzą parami (długa i bardzo krótka), są wyrównywane, więc 1% i 0.1% low na kartach i w raporcie nie są
  zaniżone. Raport pokazuje też FPS bez generatora. Plik `-frames.csv` zawsze zawiera surowe czasy.
- Nowe pola w `config.toml`: `record_hotkey`, `record_seconds`, `frame_generation`.
### Poprawione
- Znaczniki czasu klatek z ETW były w innym zegarze niż reszta pomiaru, przez co gra, która przestała
  wyświetlać klatki, nie wypadała z pomiaru FPS po 2 s.

## [0.9.1] - 2026-12-22
### Poprawione
- Overlay niewidoczny w niektórych grach (np. The Outer Worlds 2) mimo trybu bez ramki: system spychał
  jego okno pod grę, a program ustawiał „zawsze na wierzchu” tylko przy starcie. Teraz pozycja jest
  sprawdzana co ok. 0,5 s i w razie potrzeby przywracana, bez odbierania grze fokusu.

## [0.9.0] - 2026-12-14
### Dodane
- Metryki dysku: odczyt i zapis (MB/s, od 1000 w GB/s) oraz aktywność dysku w % (jak „Aktywny czas”
  w Menedżerze zadań). Źródło: liczniki PDH `PhysicalDisk`, bez uprawnień administratora.
- Metryki sieci: pobieranie i wysyłanie (Mb/s, od 1000 w Gb/s). Liczone tylko karty fizyczne
  (bez VPN, Hyper-V, WSL), żeby ruch nie był liczony podwójnie. Źródło: `GetIfTable2`.
- „Ogólne → Dysk i sieć”: wybór dysku i karty sieciowej („Wszystkie” = suma). Odłączone urządzenie
  zostaje na liście jako niedostępne. Nowe pola w `config.toml`: `disk`, `network_adapter`.
- Ikony kart „Dysk” i „Sieć”. Nowa karta dysku od razu z zapisem na wykresie, karta sieci z wysyłaniem.
### Poprawione
- Etykieta dodatkowej metryki w nagłówku karty nachodziła na główną wartość przy szerokiej jednostce
  (np. „163 MB/s”). Gdy brakuje miejsca, etykieta jest pomijana - zostaje kropka legendy i wartość.

## [0.8.1] - 2026-12-10
### Poprawione
- Wysokie zużycie CPU przy uruchomieniu jako administrator: FPS był mierzony także dla przeglądarek
  i innych programów wyświetlających klatki (np. film na YouTube), a wtedy wykres czasu klatki
  i cały overlay odświeżały się ~30 razy na sekundę, nawet bez gry. Teraz FPS jest mierzony
  **tylko w grach** - w programie, którego okno zajmuje cały monitor (pełny ekran albo okno bez ramki).
  Pomijane są pulpit Windows (explorer też wysyła klatki), okna ukryte przez system i nakładki
  (okna narzędziowe / przezroczyste dla myszy). Zmierzone na i5-14600KF przy filmie w przeglądarce:
  z ~7,7% do ~4% jednego rdzenia.
- Zmiana mierzonej gry jest zapisywana w `overlay.log` (łatwiej sprawdzić, co jest mierzone).
- Wykres czasu klatki odświeża się klatka po klatce tylko wtedy, gdy ktoś go ogląda (overlay widoczny
  z kartą czasu klatki albo otwarte okno konfiguracji); w pozostałych przypadkach co interwał odczytu.
### Zmienione
- Jasna informacja, że FPS jest mierzony tylko w grach: napis „Brak gry na pełnym ekranie” na wykresie
  karty FPS bez gry, opis w „Ogólne → Pomiar FPS”, w oknie edycji karty z metrykami FPS i w „Czujniki”.

## [0.8.0] - 2026-12-10
### Dodane
- Autostart z Windows jako administrator: przełącznik w „Ogólne → Uruchamianie”. Tworzy zadanie
  `ArtVitals` w Harmonogramie zadań (start po zalogowaniu, opóźnienie 10 s, najwyższe uprawnienia),
  więc FPS, temperatura CPU i wentylatory działają bez pytania UAC przy każdym starcie.
  - Gdy program działa bez uprawnień administratora, zmiana prosi raz o zgodę (UAC).
  - Zadanie ma normalny priorytet (domyślny priorytet zadań obniża też priorytet I/O),
    bez limitu czasu i bez zatrzymywania na baterii.
  - Po przeniesieniu wersji portable okno pokazuje, że zadanie uruchamia inny plik,
    i pozwala jednym kliknięciem wskazać bieżący.

## [0.7.0] - 2026-11-30
### Dodane
- Nowy typ karty „Kompaktowy”: wszystkie metryki w jednym wierszu (np. `CPU 34% ▼12 ▲98 | 4.14 GHz`).
  Każdą kartę można zamienić na pasek (i z powrotem) w „Typ karty”; overlay pokazuje każdą kartę
  tak, jak jest ustawiona.
  - Pasek może łączyć metryki z różnych podzespołów (np. GPU + RAM), do 6 dodatkowych metryk.
    Po powrocie do zwykłej karty metryki z innego podzespołu są usuwane.
  - Własny rozmiar czcionki (9-40 pt) - wysokość paska wynika z czcionki; zmiana także ciągnięciem
    rogu paska w podglądzie.
  - Przełączniki: etykiety dodatkowych metryk, min/max metryki głównej z historii, kreski między
    wartościami, mini-wykres na końcu. Kolor i krycie tła oraz kolor tytułu jak w kartach.
  - VRAM i użyty RAM pokazywane jako „użyte/całość GB”.
  - Szerokość dopasowuje się do zawartości po jej zmianie i przyciskiem „Dopasuj szerokość”
    (z zapasem na największe wartości, więc ramka nie skacze przy zmianie cyfr).

## [0.6.1] - 2026-11-25
### Poprawione
- Czarny ekran po wyjściu z gry / przy przełączaniu aplikacji: okno overlaya jest o 1 punkt niższe
  niż monitor, żeby Windows i sterownik nie traktowały go jak aplikacji pełnoekranowej.

## [0.6.0] - 2026-11-24
### Dodane
- Licencja MPL-2.0 (plik `LICENSE`) i repozytorium https://github.com/nirrar/ArtVitals.
- Zegary od 1 GHz wyświetlane w GHz (np. 2.73 GHz, 10.7 GHz), poniżej 1 GHz dalej w MHz.
- Karta „Wentylatory”: własna nazwa każdego wentylatora (np. „Pompa AIO” dla złącza płyty)
  i bieżące obroty przy każdym wentylatorze na liście w ustawieniach karty.
- Tło podglądu ekranu w oknie konfiguracji ze zrzutu z gry (z pliku PNG/JPG/BMP albo ze schowka po
  PrintScreen / Win+Shift+S) - łatwiej ustawić karty względem HUD-u gry. Zrzut jest zapisywany obok konfiguracji.
- Kolor tła kart: gotowe ciemne odcienie lub własny kolor, przycisk „Wszystkim kartom”
  (kolor i krycie tła na wszystkich kartach); ramka karty dobierana do koloru.
- Wersja portable: `config.toml` i `overlay.log` w folderze z plikiem exe, jeśli da się w nim
  zapisywać (inaczej, np. w Program Files, dalej `%APPDATA%\ArtVitals`). Przy pierwszym starcie
  konfiguracja jest kopiowana z `%APPDATA%\ArtVitals`. Zmienna `ARTVITALS_CONFIG_DIR` wymusza katalog.
- Pomiar FPS gier Vulkan i OpenGL: zdarzenia jądra grafiki (DxgKrnl Present_Info) dla procesów,
  które nie prezentują przez DXGI/D3D9 (bez podwójnego liczenia klatek gier DirectX).
- Karta „Wentylatory”: obroty pomp, wentylatorów AIO, płyty głównej i GPU z animowanym wirnikiem
  (szybkość obrotu zależna od RPM), wypełnienie PWM, temperatura cieczy AIO; wybór pokazywanych
  wentylatorów w ustawieniach karty.
- Temperatura i pobór mocy procesorów AMD (wymaga PawnIO i administratora, jak dla Intela):
  - Ryzen / Threadripper / EPYC (Zen, rodziny 17h, 19h, 1Ah) - temperatura pakietu „Tctl/Tdie”
    z rejestru SMN THM_TCON_CUR_TMP (z korektą -49 °C i przesunięciem Tdie dla 1600X/1700X/1800X/
    2700X/Threadripper 1000/2000, jak LibreHardwareMonitor) oraz pobór mocy pakietu z liczników RAPL AMD.
  - Starsze AMD (rodziny 10h-16h: Phenom, Athlon II, FX, APU A-series; oraz 0Fh - Athlon 64) -
    tylko temperatura (rejestry PCI / SMU, jak LibreHardwareMonitor i `k10temp`).
  - Nieobsługiwany producent lub rodzina daje czytelny komunikat w oknie „Czujniki”.
- Producent i rodzina procesora rozpoznawane przez CPUID; Intel działa bez zmian.
- Nowe moduły PawnIO.Modules 0.2.12 (to samo wydanie co `IntelMSR.bin`, LGPL-2.1), SHA-256:
  - `AMDFamily17.bin` - `dae74615761b78bdf064dfb3e136252ddcc6fc727d88f14738d0e5800d427a91`
  - `AMDFamily10.bin` - `6443080b2968474ffbc38aa4356cc56f9664349fa4b917afdb33027d6bb50525`
  - `AMDFamily0F.bin` - `a6e11619e87a97820705a6523714f22d676ce44f902631833d4429b89d509d55`
  - (`IntelMSR.bin` - `30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12`)
- Karty graficzne AMD Radeon (ADL ze sterownika, `atiadlxx.dll`): temperatura, hotspot,
  temperatura pamięci, obciążenie, zegary rdzenia i pamięci, pobór mocy, wentylator (% i RPM), VRAM.
- Karty graficzne Intel Arc i zintegrowane (Intel Graphics Control Library, `ControlLib.dll`):
  temperatura GPU i pamięci, obciążenie, zegary, pobór mocy, wentylator, VRAM (karty z własną pamięcią).
- Obroty wentylatora GPU NVIDIA (RPM) przez NVAPI, z rezerwą w NVML.
- Automatyczny wybór karty: dedykowana przed zintegrowaną, przy kilku dedykowanych kolejność
  NVIDIA, AMD, Intel. Okno „Czujniki” wyjaśnia, którego odczytu (hotspot / pamięć) brakuje i dlaczego.
- Interfejs po angielsku. Język wybierany automatycznie z języka interfejsu Windows (polski system
  -> polski, każdy inny -> angielski) albo ręcznie: Ogólne -> „Język / Language” (Auto (system) /
  Polski / English), zmiana działa od razu (okno konfiguracji, menu zasobnika, napisy na kartach).
  Nowe pole `language` w `config.toml` (`auto` / `pl` / `en`, domyślnie `auto`) - stare pliki
  wczytują się bez zmian.
- Przetłumaczone także komunikaty czujników w oknie „Czujniki” (CPU, PawnIO, FPS) i okno
  „program już działa”, a także komunikaty czujników GPU i wentylatorów.
- Odczyt wentylatorów płyty głównej z układu Super I/O (tylko odczyt, bez sterowania): Nuvoton
  NCT6771F-NCT6799D, NCT6701D, NCT6102D/6104D/6106D, NCT6683D/NCT6686D/NCT6687D (także wariant
  płyt MSI serii 800) oraz ITE IT86xx/IT87xx, porty 0x2E i 0x4E. Wykrywanie i przeliczanie obrotów
  przeniesione z LibreHardwareMonitor (MPL-2.0); dostęp do szyny ISA synchronizowany wspólnym
  mutexem `Global\Access_ISABUS.HTP.Method`, jak w innych narzędziach. Wymaga PawnIO i administratora.
- Moduł `assets/LpcIO.bin` z PawnIO.Modules 0.2.12 (LGPL-2.1, `assets/LpcIO.LICENSE.txt`),
  SHA-256 `b3896a1cab0d808fca31fe2ebcae045d59dac690da87b17c858bb8da357eb45e`
  (paczka `release_0_2_12.zip`: `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`).
- Odczyt chłodzeń AIO przez USB HID (pompa, wentylatory, temperatura cieczy - tylko odczyt):
  NZXT Kraken X42/X52/X62/X72, X53/X63/X73, Z53/Z63/Z73, Kraken 2023 / 2023 Elite / Elite v2
  (na podstawie LibreHardwareMonitor, bez ustawiania pompy przy starcie) oraz Corsair Commander
  Core / Commander ST (Elite Capellix, Elite LCD) i Commander Core XT - pomijane, gdy działa iCUE.
  Urządzenia otwierane współdzielone, odczyt z limitem czasu ~45 ms na urządzenie.
- Nowa zależność: crate `hidapi` 2.6.7 (MIT).

### Naprawione
- Krótka etykieta użytej pamięci RAM to „RAM GB” (wcześniej dwa razy „RAM” na jednej karcie).
- Indeksy sensorów NVAPI dobierane jak w LibreHardwareMonitor (prefiks „NVIDIA GeForce RTX 40/50”),
  a dla kart bez „GeForce” w nazwie - wg architektury z NVML. Wcześniej np. „RTX 5000 Ada”
  dostawała układ kart RTX 50 (brak hotspotu, zła temperatura pamięci).
- Przy kilku kartach NVIDIA odczyty NVAPI pochodzą z tej samej karty co NVML (dopasowanie po szynie PCI).
- Opis progów kolorów karty FPS: „fPS” -> „FPS” (skróty na początku nazwy metryki zostają
  wielkimi literami).

## [0.5.0] - 2026-11-24
### Dodane
- Powiększenie tekstu kart (Ogólne → Overlay → „Powiększenie tekstu”, +0 do +10 pt względem
  tytułu karty, reszta napisów proporcjonalnie). Karty rosną razem z tekstem - tylko o miejsce
  zajęte przez napisy, więc wykresy i marginesy zachowują proporcje; ręcznie zmieniony rozmiar
  karty jest przeliczany proporcjonalnie.
- Pamięć RAM: metryki „Zajętość RAM” (%) i „Użyta pamięć RAM” (GB). Nowa karta RAM od razu
  pokazuje oba odczyty. Nie wymaga administratora.

## [0.4.1] - 2026-11-23

### Zmienione
- Średni FPS i 1% / 0.1% low liczone z osobnego, krótszego okna (domyślnie 10 s, ustawienie
  „Okno średniej i lows” w Ogólnych, 2-120 s) zamiast z całej historii wykresu (60 s) -
  przy 60 s wartości wyglądały na zamrożone, bo pojedyncza sekunda prawie ich nie zmienia.
- Wykres czasu klatki odświeżany ~30 razy na sekundę (gdy gra wyświetla klatki) zamiast raz
  na interwał odczytu - przesuwa się płynnie zamiast skokami.

### Naprawione
- Zacinanie pomiaru FPS: ETW oddawało zdarzenia klatek paczkami co 1 s, przez co FPS skakał,
  a wykres czasu klatki stał i przeskakiwał. Sesja ETW opróżnia teraz bufory co 50 ms,
  a bieżący FPS / lows są liczone od ostatniej odebranej klatki zamiast od chwili odczytu.
- Wysokie zużycie CPU przy otwartym oknie konfiguracji (35-70% rdzenia): animacje wartości
  przerysowywały oba okna z częstotliwością monitora. Animacje są teraz ograniczone do ~30 klatek/s.
- Szara linia 1 px na górnej krawędzi ekranu przy działającym programie (przesunięcie obszaru okna
  bez ramki w winit) - okno overlaya ma teraz obszar dokładnie równy ekranowi.

## [0.4.0] - 2026-11-23

### Dodane
- Pomiar klatek przez ETW (jak PresentMon): FPS, średni FPS, 1% low, 0.1% low i czas klatki
  dla gry z aktywnym oknem. Obsługuje DirectX 9-12 (Vulkan/OpenGL, gdy sterownik prezentuje
  przez DXGI). Wymaga uruchomienia jako administrator.
- Wykres czasu klatki rysowany klatka po klatce (ostatnie 240 klatek), nie z próbek co sekundę.
- Karta FPS od razu ze średnią i 1% low; okno „Czujniki” pokazuje, który proces jest mierzony.
- Ikony: pad (FPS) i stoper (czas klatki).

### Zmienione
- Progi kolorów dla FPS działają w dół („poniżej” zamiast „od”) - kolor ostrzegawczy przy spadku.
- Czas klatki z jednym miejscem po przecinku (np. 6.9 ms).

## [0.3.0] - 2026-11-23

### Dodane
- Nowe metryki GPU: hotspot, temperatura pamięci (NVAPI, jak w LibreHardwareMonitor), zegar rdzenia,
  zegar pamięci, pobór mocy, wentylator.
- Nowe metryki CPU: zegar (jak w Menedżerze zadań) i pobór mocy pakietu (liczniki energii RAPL, wymaga admina).
- Przy dodawaniu metryki do wykresu wybór: na wykresie głównym (linia we własnej skali), osobny wykres
  albo tylko wartość; tryb można zmienić później przy każdej metryce.
- Nowe ikony: płomień (hotspot), licznik (zegary), błyskawica (moc), wentylator.
- Przycisk „Anuluj” w ustawieniach ogólnych - przywraca stan z otwarcia okna (także skróty i motyw).

### Zmienione
- Nowa nazwa: **ArtVitals** (wcześniej CraftGamingBoard). Konfiguracja jest automatycznie
  przenoszona z `%APPDATA%\CraftGamingBoard` do `%APPDATA%\ArtVitals`.
- Czytelniejsza karta „Wykres”: więcej niż 2 dodatkowe wartości trafiają do siatki pod nagłówkiem
  (kropka = metryka ma linię na wykresie), osobne wykresy mają etykietę i wartość w pasku nad wykresem
  i większe odstępy.
- Podgląd w oknie ustawień karty rośnie razem z kartą (dodatkowe metryki nie ściskają podglądu).
- Okno nowej karty ma przyciski „Anuluj” / „Dodaj” - „Dodaj” faktycznie dodaje kartę.
- Okno edycji karty ma „Anuluj” (cofa zmiany od otwarcia okna) i „Gotowe” (zatwierdza).
- Zegary nie mają progów kolorów (wysoki zegar to normalna praca).
- Dodatkowe metryki zapisywane jako `[[widgets.extra]]` z polem `chart`; stary format
  (`extra = ["cpu_temp"]`, `plot_extra`) jest wczytywany i przenoszony automatycznie.

### Naprawione
- Trzecia i kolejna dodatkowa wartość nie była widoczna na karcie (kolumna w nagłówku mieści 2).
- Etykiety i wartości osobnych wykresów nachodziły na krzywą.

## [0.2.0] - 2026-11-23

### Dodane
- Ikony Phosphor (Bold, licencja MIT) na kartach i w oknie konfiguracji.
- Ikona w zasobniku systemowym: lewy klik otwiera konfigurację, menu pod prawym
  (konfiguracja, pokaż/ukryj overlay, zamknij program).
- Blokada drugiej instancji - ponowne uruchomienie otwiera okno konfiguracji działającego programu.
- Dowolna liczba dodatkowych metryk na karcie (tylko z tego samego podzespołu: CPU albo GPU),
  we wszystkich typach kart: linie na wykresie, paski, pierścienie wskaźnika, kolumna wartości.
- Drugi globalny skrót (pokaż/ukryj overlay w grze); skróty można nagrać albo ułożyć z klocków.
- Okno konfiguracji w stylu grupowanych list z wyskakującymi oknami nad rozmytym tłem
  i żywym podglądem konfigurowanej karty.
- Powiększanie i przesuwanie podglądu ekranu.

### Zmienione
- Dodatkowa metryka zawsze ma etykietę (np. „CPU TEMP”).
- Progi kolorów w ustawieniach karty opisują, której metryki dotyczą (np. „Progi kolorów: Obciążenie CPU”).
- Okno ustawień ma ~40% szerokości i co najmniej 70% wysokości okna programu.
- Wyższa domyślna karta „Pasek” - pasek nie nachodzi już na wartość.
- Stary klucz `secondary` w `config.toml` jest automatycznie przenoszony do listy `extra`.

### Naprawione
- Overlay był niewidoczny (styl okna warstwowego bez atrybutów).
- Szara ramka i cień wokół ekranu przy działającym overlayu.
- Druga instancja kasowała plik logu pierwszej.
- Wyskakujące okno otwierało się przewinięte; pasek przewijania zasłaniał kontrolki.

## [0.1.0] - 2026-11-23

### Dodane
- Pierwsza wersja: przezroczysty overlay click-through nad grą, karty CPU/GPU
  (wykres, wskaźnik, pasek, liczba), własne czujniki (PDH, PawnIO, NVML),
  okno konfiguracji z przeciąganiem i przyciąganiem kart, zapis do `config.toml`
  z przeładowaniem na żywo.

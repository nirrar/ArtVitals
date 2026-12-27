//! Nagrywanie sesji: probki wszystkich metryk + kazda klatka gry, na koniec raport.
//!
//! `Recorder` jest wspoldzielony: UI wola `start` / `request_stop` i czyta `status`, a watek
//! czujnikow po kazdym odczycie wola `tick` (dopisanie danych, automatyczny stop). Zapis plikow
//! idzie w osobnym watku, zeby dluga sesja nie przyciela ani overlaya, ani odczytow.
//!
//! Kazda sesja ma wlasny katalog `recordings\<gra>-<data>_<godzina>\` obok config.toml:
//! - `<gra>-<data>.html` - raport z wykresami (`report`), jeden plik bez zaleznosci z sieci,
//! - `<gra>-<data>.csv` - metryki co interwal odczytu, `<gra>-<data>-frames.csv` - kazda klatka,
//!
//! `recordings\comparisons\` - porownania dwoch nagran (`compare`).
//! Wspolny `recordings\summary.csv` ma jeden wiersz na sesje.
//!
//! Klatki trzymaja sie jednej gry: tej ze startu, a gdy jej nie bylo - pierwszej, ktora sie pojawi.
//! Zalezy od `sensors` (odczyty) i zrodla klatek `FrameSource` (ETW albo tryb demo).

pub mod compare;
mod report;

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::w;

use crate::i18n::tr;
use crate::metrics::{Device, GpuLimit, Metric};
use crate::sensors::SensorData;

const FOLDER_NAME: &str = "recordings";
/// Odchylka czasu klatki od sumy poprzednich, powyzej ktorej zapisujemy skok (przerwa w grze).
const FRAME_GAP_S: f32 = 0.002;

/// Klatka: (sekunda sesji, czas klatki w ms).
pub type Frame = (f32, f32);

/// Skad biora sie klatki gry (sesja ETW, tryb demo, testy).
pub trait FrameSource {
    /// Gra mierzona w tej chwili: (PID, nazwa pliku exe).
    fn game(&self) -> Option<(u32, String)>;
    /// Klatki procesu nowsze niz znacznik `after`: (znacznik, czas klatki w ms), rosnaco.
    fn frames_since(&self, pid: u32, after: i64) -> Vec<(i64, f32)>;
    /// Biezacy znacznik czasu (w jednostkach `frames_since`).
    fn now(&self) -> i64;
    /// Ile jednostek znacznika to sekunda.
    fn frequency(&self) -> f64;
    /// Czy proces gry jeszcze dziala.
    fn is_running(&self, pid: u32) -> bool;
}

struct Sample {
    t: f32,
    values: [Option<f32>; Metric::ALL.len()],
}

/// Dane jednej sesji.
struct Session {
    started: Instant,
    /// Czas lokalny startu: rok, miesiac, dzien, godzina, minuta, sekunda.
    date: [u16; 6],
    limit: Option<Duration>,
    /// Czy wyrownac klatki z generatora przed zapisem raportu.
    frame_generation: bool,
    game: Option<(u32, String)>,
    /// Znacznik startu sesji - ustalany przy pierwszym odczycie.
    origin: Option<i64>,
    cursor: i64,
    duration_s: f32,
    samples: Vec<Sample>,
    frames: Vec<Frame>,
    /// Dla kazdej klatki: czy policzyla ja gra. Puste = generator nie byl uwzgledniany albo nie dzialal.
    real: Vec<bool>,
    cpu_name: Option<String>,
    gpu_name: Option<String>,
    vram_total_mb: Option<f32>,
    ram_total_gb: Option<f32>,
}

impl Session {
    fn new(limit: Option<Duration>, frame_generation: bool) -> Self {
        Self {
            started: Instant::now(),
            date: local_time(),
            limit,
            frame_generation,
            game: None,
            origin: None,
            cursor: 0,
            duration_s: 0.0,
            samples: Vec::new(),
            frames: Vec::new(),
            real: Vec::new(),
            cpu_name: cpu_name(),
            gpu_name: None,
            vram_total_mb: None,
            ram_total_gb: None,
        }
    }

    fn over_limit(&self) -> bool {
        self.limit.is_some_and(|limit| self.started.elapsed() >= limit)
    }

    /// Dopisuje odczyt; `false` = gra zostala zamknieta i nagranie trzeba skonczyc.
    fn record(&mut self, t: f32, data: &SensorData, source: Option<&dyn FrameSource>) -> bool {
        self.gpu_name = data.gpu_name.clone();
        self.vram_total_mb = data.vram_total_mb;
        self.ram_total_gb = data.ram_total_gb;
        let measured = source.and_then(FrameSource::game);
        if self.game.is_none() {
            self.game = measured.clone();
        }
        let mut running = true;
        if let Some(source) = source {
            let frequency = source.frequency();
            let origin = *self.origin.get_or_insert_with(|| source.now() - (f64::from(t) * frequency) as i64);
            self.cursor = self.cursor.max(origin);
            if let Some((pid, _)) = &self.game {
                for (stamp, ms) in source.frames_since(*pid, self.cursor) {
                    self.cursor = stamp;
                    let second = ((stamp - origin) as f64 / frequency) as f32;
                    // Znacznik spoza sesji (np. w innych jednostkach) rozciagnalby raport na lata.
                    if second <= t + 1.0 {
                        self.frames.push((second, ms));
                    }
                }
                running = source.is_running(*pid);
            }
        }
        let mut values = data.current;
        // Alt+Tab do innej gry nie moze dopisac jej FPS do tej sesji.
        if measured.map(|(pid, _)| pid) != self.game.as_ref().map(|(pid, _)| *pid) {
            for metric in Metric::ALL.into_iter().filter(|m| m.device() == Device::Game) {
                values[metric.index()] = None;
            }
        }
        self.samples.push(Sample { t, values });
        self.duration_s = t;
        running
    }

    /// Obcina nadmiar ponad limit (odczyt konczacy przychodzi chwile po nim).
    fn trim(&mut self) {
        if let Some(limit) = self.limit.map(|l| l.as_secs_f32())
            && self.duration_s > limit
        {
            self.duration_s = limit;
            self.frames.retain(|(t, _)| *t <= limit);
            self.samples.retain(|s| s.t <= limit);
        }
    }

    /// Dzieli czas par z generatora po rowno. Chwila klatki przesuwa sie razem z jej czasem,
    /// a koniec kazdej serii zostaje na miejscu.
    fn even_out_generated(&mut self) {
        let times: Vec<f32> = self.frames.iter().map(|(_, ms)| *ms).collect();
        let evened = crate::sensors::fps::even_out_generated(&times);
        if evened.iter().all(|(_, real)| *real) {
            return;
        }
        let mut shift = 0.0f64;
        for (frame, (ms, real)) in self.frames.iter_mut().zip(evened) {
            // Nowa seria zaczyna od zera, zeby bledy zaokraglen sie nie sumowaly.
            if real {
                shift = 0.0;
            }
            shift += f64::from(ms - frame.1) / 1000.0;
            *frame = ((f64::from(frame.0) + shift) as f32, ms);
            self.real.push(real);
        }
    }

    fn game_name(&self) -> Option<&str> {
        self.game.as_ref().map(|(_, name)| name.as_str())
    }

    fn date_text(&self) -> String {
        let [y, mo, d, h, mi, s] = self.date;
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
    }

    /// Wartosci metryki z calej sesji (bez brakow).
    fn values(&self, metric: Metric) -> impl Iterator<Item = f32> + '_ {
        self.samples.iter().filter_map(move |s| s.values[metric.index()]).filter(|v| v.is_finite())
    }
}

/// Podsumowanie klatek - te same definicje co na kartach i w raporcie (percentyl czasu klatki).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameSummary {
    pub avg_fps: Option<f32>,
    pub low1_fps: Option<f32>,
    pub low01_fps: Option<f32>,
}

fn summarize(frames: &[Frame]) -> FrameSummary {
    let mut times: Vec<f32> = frames.iter().map(|(_, ms)| *ms).collect();
    times.sort_by(f32::total_cmp);
    let to_fps = |ms: f32| 1000.0 / ms;
    let mean = times.iter().map(|ms| f64::from(*ms)).sum::<f64>() / times.len().max(1) as f64;
    FrameSummary {
        avg_fps: (!times.is_empty()).then(|| to_fps(mean as f32)),
        low1_fps: crate::sensors::fps::percentile(&times, 0.99).map(to_fps),
        low01_fps: crate::sensors::fps::percentile(&times, 0.999).map(to_fps),
    }
}

/// Zapisane nagranie.
#[derive(Debug, Clone)]
pub struct Saved {
    pub report: PathBuf,
    pub duration_s: f32,
    pub summary: FrameSummary,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Recording {
        session: Box<Session>,
        stop: bool,
    },
    Saving,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Idle,
    /// Trwa nagrywanie (od ilu sekund).
    Recording(f32),
    Saving,
}

#[derive(Default)]
struct Shared {
    state: State,
    result: Option<Result<Saved, String>>,
}

#[derive(Clone, Default)]
pub struct Recorder {
    shared: Arc<Mutex<Shared>>,
}

impl Recorder {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn status(&self) -> Status {
        match &self.lock().state {
            State::Idle => Status::Idle,
            State::Recording { session, .. } => Status::Recording(session.started.elapsed().as_secs_f32()),
            State::Saving => Status::Saving,
        }
    }

    /// Zaczyna nagranie; bez skutku, gdy poprzednie jeszcze trwa albo sie zapisuje.
    pub fn start(&self, limit: Option<Duration>, frame_generation: bool) {
        let mut shared = self.lock();
        if matches!(shared.state, State::Idle) {
            log::info!("Nagrywanie: start (limit: {limit:?})");
            shared.state = State::Recording { session: Box::new(Session::new(limit, frame_generation)), stop: false };
        }
    }

    /// Konczy nagranie przy najblizszym odczycie (watek czujnikow budzi sie od razu - `needs_tick`).
    pub fn request_stop(&self) {
        if let State::Recording { stop, .. } = &mut self.lock().state {
            *stop = true;
        }
    }

    /// Czy watek czujnikow ma przerwac czekanie i zrobic odczyt konczacy nagranie.
    pub fn needs_tick(&self) -> bool {
        matches!(&self.lock().state, State::Recording { session, stop } if *stop || session.over_limit())
    }

    /// Wynik ostatniego zapisu (raz).
    pub fn take_result(&self) -> Option<Result<Saved, String>> {
        self.lock().result.take()
    }

    /// Dopisuje odczyt. Gdy nagranie sie konczy, zapisuje je w tle i wola `done`.
    pub fn tick(&self, data: &SensorData, source: Option<&dyn FrameSource>, done: impl FnOnce() + Send + 'static) {
        let session = {
            let mut shared = self.lock();
            let State::Recording { session, stop } = &mut shared.state else { return };
            let running = session.record(session.started.elapsed().as_secs_f32(), data, source);
            if running && !*stop && !session.over_limit() {
                return;
            }
            let State::Recording { session, .. } = std::mem::replace(&mut shared.state, State::Saving) else { return };
            session
        };
        let recorder = self.clone();
        let spawned = std::thread::Builder::new().name("recording-save".to_owned()).spawn(move || {
            recorder.save(session);
            done();
        });
        if let Err(err) = spawned {
            let mut shared = self.lock();
            shared.state = State::Idle;
            shared.result = Some(Err(err.to_string()));
        }
    }

    /// Zapis przy zamykaniu programu: trwajace nagranie od razu, trwajacy zapis - czekamy na koniec.
    pub fn finish_blocking(&self) {
        let state = {
            let mut shared = self.lock();
            match shared.state {
                State::Recording { .. } => std::mem::replace(&mut shared.state, State::Saving),
                _ => State::Idle,
            }
        };
        if let State::Recording { session, .. } = state {
            self.save(session);
        }
        let started = Instant::now();
        while self.status() == Status::Saving && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn save(&self, mut session: Box<Session>) {
        session.trim();
        let result = save_session(&mut session, &folder());
        match &result {
            Ok(saved) => log::info!("Nagrywanie: zapisano {}", saved.report.display()),
            Err(err) => log::error!("Nagrywanie: zapis nieudany: {err}"),
        }
        let mut shared = self.lock();
        shared.state = State::Idle;
        shared.result = Some(result);
    }
}

/// Katalog z nagraniami.
pub fn folder() -> PathBuf {
    crate::config::config_dir().join(FOLDER_NAME)
}

/// Najnowszy raport na dysku.
pub fn latest_report() -> Option<PathBuf> {
    std::fs::read_dir(folder())
        .ok()?
        .filter_map(|entry| {
            let dir = entry.ok()?.path();
            let path = dir.join(dir.file_name()?).with_added_extension("html");
            let modified = path.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .max()
        .map(|(_, path)| path)
}

/// Otwiera plik albo katalog przez explorer.exe - przegladarka startuje wtedy ze zwyklymi
/// uprawnieniami, nawet gdy ArtVitals dziala jako administrator.
pub fn open(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("explorer").arg(path).spawn().map(|_| ())
}

fn save_session(session: &mut Session, dir: &Path) -> Result<Saved, String> {
    let text = |err: std::io::Error| err.to_string();
    if session.samples.is_empty() {
        return Err(tr("nagranie jest puste", "the recording is empty").to_owned());
    }
    let root = dir;
    let base = free_base_name(session, root);
    let dir = &root.join(&base);
    std::fs::create_dir_all(dir).map_err(text)?;
    // Plik z klatkami zostaje surowy - dokladnie to, co podal system.
    if !session.frames.is_empty() {
        std::fs::write(dir.join(format!("{base}-frames.csv")), frames_csv(session)).map_err(text)?;
    }
    if session.frame_generation {
        session.even_out_generated();
    }
    let summary = summarize(&session.frames);
    let report = dir.join(format!("{base}.html"));
    std::fs::write(&report, report::render(session)).map_err(text)?;
    std::fs::write(dir.join(format!("{base}.csv")), samples_csv(session)).map_err(text)?;
    // Raport juz jest - plik otwarty np. w Excelu nie moze przekreslic calego zapisu.
    if let Err(err) = append_summary(session, &summary, &base, &root.join("summary.csv")) {
        log::warn!("Nagrywanie: summary.csv: {err}");
    }
    Ok(Saved { report, duration_s: session.duration_s, summary })
}

/// Nazwa katalogu sesji i jej plikow (bez rozszerzenia), np. `TheOuterWorlds2-2026-12-22_21-40-05`.
fn free_base_name(session: &Session, dir: &Path) -> String {
    let base = format!("{}-{}", file_stem(session.game_name()), session.date_text().replace(' ', "_").replace(':', "-"));
    (1..)
        .map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") })
        .find(|name| !dir.join(name).exists())
        .unwrap_or(base)
}

/// Nazwa gry bez rozszerzenia, tylko ze znakami bezpiecznymi w nazwie pliku.
fn file_stem(game: Option<&str>) -> String {
    let safe: String = display_name(game.unwrap_or("session"))
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' })
        .take(60)
        .collect();
    if safe.is_empty() { "session".to_owned() } else { safe }
}

/// Czytelna nazwa gry z pliku exe: bez `.exe` i dopisku silnika Unreal (`-Win64-Shipping`).
fn display_name(exe: &str) -> &str {
    let name = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    ["-Win64-Shipping", "-WinGDK-Shipping", "-Win32-Shipping"]
        .into_iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
}

fn samples_csv(session: &Session) -> String {
    let mut csv = String::from("time_s");
    for metric in Metric::ALL {
        let unit = metric.unit().trim();
        let _ = if unit.is_empty() { write!(csv, ",{}", metric.key()) } else { write!(csv, ",{} [{unit}]", metric.key()) };
    }
    csv.push('\n');
    for sample in &session.samples {
        let _ = write!(csv, "{:.3}", sample.t);
        for (metric, value) in Metric::ALL.into_iter().zip(sample.values) {
            csv.push(',');
            if let Some(value) = value.filter(|_| metric.is_state()) {
                csv.push_str(GpuLimit::from_value(value).key());
            } else if let Some(value) = value.filter(|v| v.is_finite()) {
                let _ = write!(csv, "{value:.2}");
            }
        }
        csv.push('\n');
    }
    csv
}

fn frames_csv(session: &Session) -> String {
    let mut csv = String::with_capacity(session.frames.len() * 18 + 32);
    csv.push_str("time_s,frame_time_ms\n");
    for (t, ms) in &session.frames {
        let _ = writeln!(csv, "{t:.4},{ms:.3}");
    }
    csv
}

fn append_summary(session: &Session, summary: &FrameSummary, base: &str, path: &Path) -> std::io::Result<()> {
    let new = !path.exists();
    let mut row = String::new();
    if new {
        row.push_str("date,game,duration_s,frames,avg_fps,low1_fps,low01_fps,max_cpu_temp_c,max_gpu_temp_c,report\n");
    }
    let number = |v: Option<f32>| v.map(|v| format!("{v:.1}")).unwrap_or_default();
    let max = |metric| session.values(metric).reduce(f32::max);
    // Przecinek w nazwie pliku exe rozjechalby kolumny.
    let game = session.game_name().unwrap_or_default().replace([',', '"'], "_");
    let _ = writeln!(
        row,
        "{},{game},{:.1},{},{},{},{},{},{},{base}/{base}.html",
        session.date_text(),
        session.duration_s,
        session.frames.len(),
        number(summary.avg_fps),
        number(summary.low1_fps),
        number(summary.low01_fps),
        number(max(Metric::CpuTemp)),
        number(max(Metric::GpuTemp)),
    );
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(row.as_bytes())
}

/// Czas `m:ss` albo `h:mm:ss`.
pub fn clock_text(seconds: f32) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn local_time() -> [u16; 6] {
    let t = unsafe { GetLocalTime() };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond]
}

/// Nazwa procesora z rejestru (dziala bez administratora, inaczej niz PawnIO).
fn cpu_name() -> Option<String> {
    let mut buffer = [0u16; 128];
    let mut size = size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    status.ok().ok()?;
    let text = String::from_utf16_lossy(&buffer[..size as usize / 2]);
    let text = text.trim_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zrodlo klatek 100 FPS z jednym zacieciem; 1 jednostka znacznika = 1 ms.
    struct Fake {
        game: Option<(u32, String)>,
        now: i64,
        running: bool,
    }

    impl FrameSource for Fake {
        fn game(&self) -> Option<(u32, String)> {
            self.game.clone()
        }
        fn frames_since(&self, pid: u32, after: i64) -> Vec<(i64, f32)> {
            assert_eq!(pid, 7);
            (0..=self.now / 10).map(|i| (i * 10, 10.0)).filter(|(t, _)| *t > after).collect()
        }
        fn now(&self) -> i64 {
            self.now
        }
        fn frequency(&self) -> f64 {
            1000.0
        }
        fn is_running(&self, _pid: u32) -> bool {
            self.running
        }
    }

    fn game(pid: u32) -> Option<(u32, String)> {
        Some((pid, "Game-Win64-Shipping.exe".to_owned()))
    }

    pub(super) fn session() -> Session {
        let mut session = Session::new(None, false);
        session.date = [2026, 12, 22, 21, 40, 5];
        let mut data = SensorData::default();
        data.current[Metric::GpuLoad.index()] = Some(97.0);
        data.current[Metric::Fps.index()] = Some(100.0);
        for i in 0..=4i64 {
            // Sesja zaczela sie w chwili 5000 - starsze klatki do niej nie naleza.
            let source = Fake { game: game(7), now: 5000 + i * 500, running: true };
            assert!(session.record(i as f32 * 0.5, &data, Some(&source)));
        }
        session
    }

    #[test]
    fn frames_are_recorded_once_and_only_from_the_session() {
        let session = session();
        assert_eq!(session.frames.len(), 200);
        assert!((session.frames[0].0 - 0.01).abs() < 1e-4);
        assert!((session.frames.last().unwrap().0 - 2.0).abs() < 1e-4);
        let summary = summarize(&session.frames);
        assert!((summary.avg_fps.unwrap() - 100.0).abs() < 0.01 && (summary.low1_fps.unwrap() - 100.0).abs() < 0.01);
        assert_eq!(summarize(&[]), FrameSummary::default());
    }

    #[test]
    fn other_game_does_not_leak_fps_and_closing_the_game_ends_recording() {
        let mut session = session();
        let mut data = SensorData::default();
        data.current[Metric::Fps.index()] = Some(300.0);
        let other = Fake { game: game(8), now: 7500, running: true };
        assert!(session.record(2.5, &data, Some(&other)));
        assert_eq!(session.samples.last().unwrap().values[Metric::Fps.index()], None);
        let closed = Fake { game: None, now: 8000, running: false };
        assert!(!session.record(3.0, &data, Some(&closed)));
    }

    #[test]
    fn frames_with_timestamps_outside_the_session_are_dropped() {
        // Tak wygladaly znaczniki FILETIME porownane z QPC: sesja "trwala" 426 lat.
        struct Wrong;
        impl FrameSource for Wrong {
            fn game(&self) -> Option<(u32, String)> {
                game(7)
            }
            fn frames_since(&self, _pid: u32, _after: i64) -> Vec<(i64, f32)> {
                vec![(134_424_391_680_000_000, 10.0)]
            }
            fn now(&self) -> i64 {
                5000
            }
            fn frequency(&self) -> f64 {
                1e7
            }
            fn is_running(&self, _pid: u32) -> bool {
                true
            }
        }
        let mut session = Session::new(None, false);
        assert!(session.record(1.0, &SensorData::default(), Some(&Wrong)));
        assert!(session.frames.is_empty());
    }

    #[test]
    fn generated_frames_keep_the_session_timeline() {
        let mut s = session();
        s.even_out_generated();
        assert!(s.real.is_empty(), "bez generatora nic sie nie zmienia");
        // Pary 19.6 + 0.4 ms: ten sam czas trwania, 100 FPS na ekranie, 50 policzonych.
        s.frames = (0..200).map(|i| { let pair = (i / 2) as f32 * 0.02; if i % 2 == 0 { (pair + 0.0196, 19.6) } else { (pair + 0.02, 0.4) } }).collect();
        s.even_out_generated();
        assert!(s.frames.iter().enumerate().all(|(i, (t, ms))| (t - (i + 1) as f32 * 0.01).abs() < 1e-4 && (ms - 10.0).abs() < 1e-3));
        assert_eq!(s.real.iter().filter(|r| **r).count(), 100);
        assert!((summarize(&s.frames).low1_fps.unwrap() - 100.0).abs() < 0.1);
    }

    #[test]
    fn trim_cuts_everything_after_the_limit() {
        let mut session = session();
        session.limit = Some(Duration::from_secs(1));
        session.trim();
        assert_eq!((session.duration_s, session.frames.len(), session.samples.len()), (1.0, 100, 3));
    }

    #[test]
    fn saves_all_files_and_appends_summary() {
        let dir = std::env::temp_dir().join(format!("artvitals-rec-test-{}", std::process::id()));
        let first = save_session(&mut session(), &dir).unwrap();
        let second = save_session(&mut session(), &dir).unwrap();
        assert_eq!(first.report.file_name().unwrap(), "Game-2026-12-22_21-40-05.html");
        assert_eq!(second.report.file_name().unwrap(), "Game-2026-12-22_21-40-05-2.html");
        assert_eq!(first.report.parent().unwrap(), dir.join("Game-2026-12-22_21-40-05"));
        let summary = std::fs::read_to_string(dir.join("summary.csv")).unwrap();
        assert_eq!(summary.lines().count(), 3);
        let columns = |line: &str| line.split(',').count();
        assert!(summary.lines().all(|l| columns(l) == 10));
        let csv = std::fs::read_to_string(dir.join("Game-2026-12-22_21-40-05/Game-2026-12-22_21-40-05.csv")).unwrap();
        assert!(csv.starts_with("time_s,cpu_load [%],") && csv.lines().all(|l| columns(l) == Metric::ALL.len() + 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_and_clock_are_readable() {
        assert_eq!(display_name("TheOuterWorlds2-Win64-Shipping.exe"), "TheOuterWorlds2");
        assert_eq!(file_stem(Some("a b/c.exe")), "a_b_c");
        assert_eq!(file_stem(None), "session");
        assert_eq!((clock_text(65.9), clock_text(3661.0)), ("1:05".to_owned(), "1:01:01".to_owned()));
    }
}

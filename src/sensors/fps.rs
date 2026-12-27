//! Pomiar klatek (FPS, sredni FPS, 1% / 0.1% low, czas klatki) przez ETW - jak PresentMon.
//!
//! Wlasna sesja ETW czasu rzeczywistego subskrybuje zdarzenia "Present" dostawcow:
//! - Microsoft-Windows-DXGI {CA11C036-0102-4A2D-A6AD-F03CFED5D3C9}: Present_Start (42)
//!   i PresentMultiplaneOverlay_Start (55) - DirectX 10/11/12 (i Vulkan/OpenGL, gdy sterownik
//!   prezentuje przez DXGI); prezentacje z flaga DXGI_PRESENT_TEST sa pomijane (nic nie wyswietlaja),
//! - Microsoft-Windows-D3D9 {783ACA0A-790E-4D7F-8451-AA850511C6B9}: Present_Start (1) - DirectX 9,
//! - Microsoft-Windows-DxgKrnl {802EC45A-1E99-4B83-9920-87C98277BA9D}: Present_Info (0xB8) -
//!   prezentacje przez jadro grafiki (D3DKMTPresent), czyli tez Vulkan i OpenGL, ktore omijaja DXGI.
//!   Filtrowane po ID zdarzenia (jak w PresentMon), bo slowo kluczowe Base wlacza bardzo duzo zdarzen.
//!   Gry DirectX generuja zdarzenia z obu warstw - dla procesu, ktory wysyla Present z DXGI/D3D9,
//!   zdarzenia DxgKrnl sa pomijane (bez podwojnego liczenia klatek).
//!
//! Identyfikatory wziete z PresentMon (PresentData/ETW/*.h, licencja MIT).
//! Czas klatki = odstep miedzy kolejnymi prezentacjami procesu ("MsBetweenPresents").
//! Mierzone sa tylko gry: procesy z oknem zajmujacym caly monitor (pelny ekran albo okno bez ramki).
//! Pierwszenstwo ma proces z aktywnym oknem, potem najaktywniejszy inny taki proces.
//! Przegladarki, komunikatory itp. w zwyklych oknach tez wysylaja Present - bez tego filtra
//! overlay pokazywal ich FPS i bez gry odswiezal wykres czasu klatki ~30 razy na sekunde.
//! Wymaga uprawnien administratora (tworzenie sesji ETW).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HWND, LPARAM, RECT, STILL_ACTIVE,
};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, ENABLE_TRACE_PARAMETERS, ENABLE_TRACE_PARAMETERS_VERSION_2,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_ENABLE_PROPERTY_IGNORE_KEYWORD_0, EVENT_FILTER_DESCRIPTOR,
    EVENT_FILTER_TYPE_EVENT_ID, EVENT_HEADER_FLAG_32_BIT_HEADER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP,
    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_RAW_TIMESTAMP, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, ProcessTrace, StartTraceW,
    TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetShellWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, GUID, HSTRING, PWSTR};

const SESSION_NAME: &str = "ArtVitals-FrameTiming";
const DXGI_PROVIDER: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9_PROVIDER: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const DXGKRNL_PROVIDER: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
/// Microsoft_Windows_DxgKrnl: Base (0x1) | Present (0x8000000), bez bitu Performance (PresentMon
/// tez go usuwa). Na Windows 10 zdarzenia nie maja bitu Present - wtedy dopasowuje je Base.
const DXGKRNL_KEYWORDS: u64 = 0x0000_0000_0800_0001;
const DXGKRNL_PRESENT_INFO: u16 = 0xB8;
/// Microsoft_Windows_*_Analytic | Events - jak w PresentMon.
const PRESENT_KEYWORDS: u64 = 0x8000_0000_0000_0002;
const DXGI_PRESENT_START: u16 = 42;
const DXGI_PRESENT_MPO_START: u16 = 55;
const D3D9_PRESENT_START: u16 = 1;
const DXGI_PRESENT_TEST: u32 = 1;
/// EVENT_TRACE_USE_MS_FLUSH_TIMER (Windows 8+): `FlushTimer` w milisekundach zamiast sekund.
const EVENT_TRACE_USE_MS_FLUSH_TIMER: u32 = 0x10;
/// Co ile ms ETW oddaje zdarzenia. Zdarzen Present jest malo bajtowo, wiec bufor sam sie nie
/// zapelnia - bez krotkiego timera klatki przychodzily paczkami co 1 s (skoki FPS, stojacy wykres).
const FLUSH_TIMER_MS: u32 = 50;

/// Ile ostatnich klatek trafia na wykres czasu klatki.
pub const FRAME_GRAPH_LEN: usize = 240;
/// Odstep dluzszy niz ten nie jest klatka, tylko przerwa (np. gra w tle) - nie wchodzi do statystyk.
const MAX_FRAME_MS: f32 = 1000.0;
/// Okno "biezacego" FPS i czasu klatki.
const CURRENT_WINDOW_S: f64 = 1.0;
/// Proces bez klatek przez tyle sekund przestaje byc mierzony.
const ACTIVE_TIMEOUT_S: f64 = 2.0;
/// Klatki starsze niz tyle sekund sa usuwane (gorna granica okna statystyk).
const MAX_KEEP_S: f64 = 600.0;
/// Jak dlugo pamietamy, czy proces ma okno gry (szukanie okien nie przy kazdym odczycie).
const GAME_CHECK_TTL: Duration = Duration::from_secs(2);

/// Skad pochodzi zdarzenie Present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresentSource {
    /// DXGI / D3D9 - warstwa API (ma pierwszenstwo).
    Api,
    /// DxgKrnl - jadro grafiki (Vulkan, OpenGL i wszystko inne).
    Kernel,
}

#[derive(Default)]
struct ProcessFrames {
    last_present: Option<i64>,
    /// Zrodlo, z ktorego liczone sa klatki tego procesu.
    source: Option<PresentSource>,
    /// Ostatnie zdarzenie z warstwy API - dopoki jest swieze, DxgKrnl jest pomijany.
    last_api_present: Option<i64>,
    /// (znacznik QPC, czas klatki w ms)
    frames: VecDeque<(i64, f32)>,
}

#[derive(Default)]
struct FrameLog {
    qpc_frequency: f64,
    processes: HashMap<u32, ProcessFrames>,
}

impl FrameLog {
    fn record_present(&mut self, pid: u32, timestamp: i64, source: PresentSource) {
        let keep = (MAX_KEEP_S * self.qpc_frequency) as i64;
        let frequency = self.qpc_frequency;
        let api_timeout = (ACTIVE_TIMEOUT_S * frequency) as i64;
        let process = self.processes.entry(pid).or_default();
        if source == PresentSource::Api {
            process.last_api_present = Some(timestamp);
        } else if process.last_api_present.is_some_and(|t| timestamp - t < api_timeout) {
            // Ta sama klatka przyszla juz z DXGI/D3D9.
            return;
        }
        if process.source != Some(source) {
            // Zmiana zrodla - odstep miedzy zdarzeniami z roznych warstw nie jest czasem klatki.
            process.source = Some(source);
            process.last_present = None;
        }
        if let Some(last) = process.last_present.replace(timestamp) {
            let ms = ((timestamp - last) as f64 / frequency * 1000.0) as f32;
            if ms > 0.0 && ms < MAX_FRAME_MS {
                process.frames.push_back((timestamp, ms));
            }
        }
        while process.frames.front().is_some_and(|(t, _)| timestamp - t > keep) {
            process.frames.pop_front();
        }
    }
}

/// Wynik pomiaru dla mierzonego procesu.
#[derive(Debug, Default, Clone)]
pub struct FpsReading {
    pub fps: Option<f32>,
    pub avg_fps: Option<f32>,
    pub low1_fps: Option<f32>,
    pub low01_fps: Option<f32>,
    pub frame_time_ms: Option<f32>,
    /// Ostatnie czasy klatek (ms) do wykresu, najstarsza pierwsza.
    pub recent_frames: Vec<f32>,
    /// Nazwa pliku exe mierzonego procesu.
    pub process: Option<String>,
}

/// Klatki mierzonego procesu: (znacznik QPC, czas klatki ms) + chwila odczytu w QPC.
struct MeasuredFrames {
    pid: u32,
    frames: Vec<(i64, f32)>,
    now: i64,
    frequency: f64,
}

pub struct FpsMonitor {
    frame_log: Arc<Mutex<FrameLog>>,
    trace: PROCESSTRACE_HANDLE,
    thread: Option<std::thread::JoinHandle<()>>,
    own_pid: u32,
    names: HashMap<u32, String>,
    /// Czy proces ma okno gry: (wynik, chwila sprawdzenia).
    game_windows: HashMap<u32, (bool, Instant)>,
    /// Ostatnio mierzona gra - zmiana trafia do logu (diagnostyka "co jest mierzone").
    last_measured: Option<u32>,
}

// Uchwyty ETW sa uzywane wylacznie z watku czujnikow (i watku ProcessTrace, ktory sam je zamyka).
unsafe impl Send for FpsMonitor {}

/// Bufor EVENT_TRACE_PROPERTIES z nazwa sesji doklejona na koncu (tak wymaga ETW).
fn properties_buffer() -> Vec<u64> {
    let name_bytes = (SESSION_NAME.encode_utf16().count() + 1) * 2;
    let total = size_of::<EVENT_TRACE_PROPERTIES>() + name_bytes;
    // Bufor u64 - wyrownanie wystarczajace dla struktury.
    let mut buffer = vec![0u64; total.div_ceil(8)];
    let props = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*props).Wnode.BufferSize = total as u32;
        (*props).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        // 1 = znaczniki czasu w jednostkach QueryPerformanceCounter.
        (*props).Wnode.ClientContext = 1;
        (*props).LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_USE_MS_FLUSH_TIMER;
        (*props).FlushTimer = FLUSH_TIMER_MS;
        (*props).LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    buffer
}

/// Zatrzymuje sesje ETW pomiaru klatek (wolane tez przy zamykaniu programu - sesja czasu
/// rzeczywistego przezylaby proces, gdyby watek czujnikow nie zdazyl sie zakonczyc).
pub fn stop_session() -> u32 {
    let mut buffer = properties_buffer();
    unsafe {
        ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            &HSTRING::from(SESSION_NAME),
            buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            EVENT_TRACE_CONTROL_STOP,
        )
        .0
    }
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    let Some(record) = (unsafe { record.as_ref() }) else { return };
    let header = &record.EventHeader;
    let id = header.EventDescriptor.Id;
    let source = if header.ProviderId == DXGKRNL_PROVIDER { PresentSource::Kernel } else { PresentSource::Api };
    let is_present = if header.ProviderId == DXGKRNL_PROVIDER {
        id == DXGKRNL_PRESENT_INFO
    } else if header.ProviderId == DXGI_PROVIDER {
        if id != DXGI_PRESENT_START && id != DXGI_PRESENT_MPO_START {
            return;
        }
        if id == DXGI_PRESENT_START {
            // Dane: wskaznik pIDXGISwapChain (4 lub 8 bajtow, zaleznie od bitowosci gry), potem Flags (u32).
            let pointer_size = if u32::from(header.Flags) & EVENT_HEADER_FLAG_32_BIT_HEADER != 0 { 4 } else { 8 };
            if usize::from(record.UserDataLength) >= pointer_size + 4 && !record.UserData.is_null() {
                let flags = unsafe {
                    std::ptr::read_unaligned((record.UserData as *const u8).add(pointer_size) as *const u32)
                };
                if flags & DXGI_PRESENT_TEST != 0 {
                    return;
                }
            }
        }
        true
    } else {
        header.ProviderId == D3D9_PROVIDER && id == D3D9_PRESENT_START
    };
    if !is_present || record.UserContext.is_null() {
        return;
    }
    let log = unsafe { &*(record.UserContext as *const Mutex<FrameLog>) };
    if let Ok(mut log) = log.lock() {
        log.record_present(header.ProcessId, header.TimeStamp, source);
    }
}

/// Filtr ID zdarzen (EVENT_FILTER_EVENT_ID) z jednym zdarzeniem - uklad jak w evntprov.h:
/// FilterIn (BOOLEAN), Reserved (UCHAR), Count (USHORT), Events[Count] (USHORT).
#[repr(C)]
struct EventIdFilter {
    filter_in: u8,
    reserved: u8,
    count: u16,
    events: [u16; 1],
}

/// Wlacza DxgKrnl tylko dla zdarzenia Present_Info (filtr ID, Windows 8.1+).
fn enable_dxgkrnl_presents(session: CONTROLTRACE_HANDLE) -> Result<(), u32> {
    let filter = EventIdFilter { filter_in: 1, reserved: 0, count: 1, events: [DXGKRNL_PRESENT_INFO] };
    let mut descriptor = EVENT_FILTER_DESCRIPTOR {
        Ptr: &filter as *const EventIdFilter as u64,
        Size: size_of::<EventIdFilter>() as u32,
        Type: EVENT_FILTER_TYPE_EVENT_ID,
    };
    let parameters = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        // Pomija zdarzenia bez slow kluczowych (tak robi PresentMon).
        EnableProperty: EVENT_ENABLE_PROPERTY_IGNORE_KEYWORD_0,
        EnableFilterDesc: &mut descriptor,
        FilterDescCount: 1,
        ..Default::default()
    };
    let status = unsafe {
        EnableTraceEx2(
            session,
            &DXGKRNL_PROVIDER,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            TRACE_LEVEL_INFORMATION as u8,
            DXGKRNL_KEYWORDS,
            0,
            0,
            Some(&parameters),
        )
    };
    if status == ERROR_SUCCESS { Ok(()) } else { Err(status.0) }
}

impl FpsMonitor {
    pub fn start() -> Result<Self, String> {
        let mut frequency = 0i64;
        unsafe { QueryPerformanceFrequency(&mut frequency) }.map_err(|err| format!("QPC: {err}"))?;
        let frame_log = Arc::new(Mutex::new(FrameLog { qpc_frequency: frequency as f64, ..Default::default() }));

        let name = HSTRING::from(SESSION_NAME);
        let mut session = CONTROLTRACE_HANDLE::default();
        let mut buffer = properties_buffer();
        let mut status =
            unsafe { StartTraceW(&mut session, &name, buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
        if status == ERROR_ALREADY_EXISTS {
            // Sesja zostala po poprzednim (np. przerwanym) uruchomieniu - zamykamy i zakladamy od nowa.
            stop_session();
            buffer = properties_buffer();
            status = unsafe { StartTraceW(&mut session, &name, buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES) };
        }
        if status == ERROR_ACCESS_DENIED {
            return Err(crate::i18n::tr("Wymaga uruchomienia jako administrator", "Requires running as administrator").to_owned());
        }
        if status != ERROR_SUCCESS {
            return Err(format!("StartTrace: {} {}", crate::i18n::tr("blad", "error"), status.0));
        }

        for provider in [DXGI_PROVIDER, D3D9_PROVIDER] {
            let status = unsafe {
                EnableTraceEx2(
                    session,
                    &provider,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                    TRACE_LEVEL_INFORMATION as u8,
                    PRESENT_KEYWORDS,
                    0,
                    0,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                stop_session();
                return Err(format!("EnableTraceEx2: {} {}", crate::i18n::tr("blad", "error"), status.0));
            }
        }
        // Vulkan/OpenGL - brak DxgKrnl nie blokuje pomiaru gier DirectX.
        if let Err(status) = enable_dxgkrnl_presents(session) {
            log::warn!("Pomiar FPS Vulkan/OpenGL (DxgKrnl) niedostepny: blad {status}");
        }

        let mut logger_name: Vec<u16> = SESSION_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let mut logfile = EVENT_TRACE_LOGFILEW {
            LoggerName: PWSTR(logger_name.as_mut_ptr()),
            // Arc zyje w FpsMonitor dluzej niz watek ProcessTrace (Drop najpierw zatrzymuje sesje).
            Context: Arc::as_ptr(&frame_log) as *mut c_void,
            ..Default::default()
        };
        // RAW_TIMESTAMP: znaczniki zdarzen w QPC. Bez tej flagi ETW przelicza je na czas systemowy
        // (FILETIME), ktorego nie da sie porownac z `QueryPerformanceCounter`.
        logfile.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        logfile.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = unsafe { OpenTraceW(&mut logfile) };
        if trace.Value == u64::MAX {
            stop_session();
            return Err(crate::i18n::tr("OpenTrace nieudane", "OpenTrace failed").to_owned());
        }

        // ProcessTrace blokuje az do zatrzymania sesji - osobny watek.
        let thread = std::thread::Builder::new()
            .name("fps-etw".to_owned())
            .spawn(move || {
                let status = unsafe { ProcessTrace(&[trace], None, None) };
                if status != ERROR_SUCCESS {
                    log::warn!("ProcessTrace zakonczone bledem {}", status.0);
                }
            })
            .map_err(|err| {
                stop_session();
                format!("{}: {err}", crate::i18n::tr("Watek ETW", "ETW thread"))
            })?;

        log::info!("Pomiar FPS (ETW) uruchomiony");
        Ok(Self { frame_log, trace, thread: Some(thread), own_pid: std::process::id(), names: HashMap::new(), game_windows: HashMap::new(), last_measured: None })
    }

    /// Pomiar dla aktywnej gry; `window_s` - okno sredniego FPS i lows (jak historia wykresu).
    /// `frame_generation` - wyrownanie klatek z generatora (`even_out_generated`).
    pub fn read(&mut self, window_s: f64, frame_generation: bool) -> FpsReading {
        let Some(mut measured) = self.measured_frames(None) else {
            return FpsReading::default();
        };
        if frame_generation {
            // Bufor siega 10 minut - wyrownujemy tylko to, co wchodzi do statystyk.
            let keep = (window_s.max(CURRENT_WINDOW_S) * measured.frequency) as i64;
            let end = measured.frames.last().map_or(0, |(t, _)| *t);
            let skip = measured.frames.partition_point(|(t, _)| end - t > keep);
            measured.frames.drain(..skip);
            even_out_measured(&mut measured.frames);
        }
        let mut reading = compute_stats(&measured.frames, measured.now, measured.frequency, window_s);
        reading.process = Some(self.process_name(measured.pid));
        reading
    }

    /// Same ostatnie czasy klatek do wykresu - tanie, wolane ~30 razy na sekunde,
    /// zeby wykres czasu klatki przesuwal sie plynnie, a nie skokami co interwal odczytu.
    pub fn recent_frames(&mut self, frame_generation: bool) -> Option<Vec<f32>> {
        let mut measured = self.measured_frames(Some(FRAME_GRAPH_LEN))?;
        if frame_generation {
            even_out_measured(&mut measured.frames);
        }
        Some(measured.frames.into_iter().map(|(_, ms)| ms).collect())
    }

    /// Wybiera mierzona gre (aktywne okno, potem najaktywniejszy proces z oknem gry)
    /// i kopiuje jej klatki (`limit` = tylko ostatnie N).
    fn measured_frames(&mut self, limit: Option<usize>) -> Option<MeasuredFrames> {
        let mut now = 0i64;
        unsafe { QueryPerformanceCounter(&mut now) }.ok()?;
        let foreground = foreground_pid();
        let own_pid = self.own_pid;
        // Kandydaci pod blokada, sprawdzanie okien juz bez niej - watek ETW nie czeka.
        let (candidates, frequency) = {
            let mut log = self.frame_log.lock().ok()?;
            let frequency = log.qpc_frequency;
            let timeout = (ACTIVE_TIMEOUT_S * frequency) as i64;
            log.processes.retain(|_, p| p.last_present.is_some_and(|t| now - t < (MAX_KEEP_S * frequency) as i64));
            // Windows uzywa PID ponownie - stara nazwa nie moze przejsc na inna gre.
            self.names.retain(|pid, _| log.processes.contains_key(pid));
            let mut active: Vec<(u32, usize)> = log
                .processes
                .iter()
                .filter(|(pid, p)| **pid != own_pid && p.last_present.is_some_and(|t| now - t < timeout))
                .map(|(pid, p)| (*pid, p.frames.iter().rev().take_while(|(t, _)| now - t < timeout).count()))
                .collect();
            // Aktywne okno pierwsze, potem wedlug liczby swiezych klatek.
            active.sort_by_key(|(pid, count)| (Some(*pid) != foreground, std::cmp::Reverse(*count)));
            (active, frequency)
        };
        let pid = candidates.into_iter().map(|(pid, _)| pid).find(|pid| self.is_game(*pid));
        if pid != self.last_measured {
            self.last_measured = pid;
            match pid {
                Some(pid) => log::info!("FPS: mierzona gra {} (PID {pid})", self.process_name(pid)),
                None => log::info!("FPS: brak gry"),
            }
        }
        let pid = pid?;
        let log = self.frame_log.lock().ok()?;
        let all = &log.processes.get(&pid)?.frames;
        let skip = limit.map_or(0, |n| all.len().saturating_sub(n));
        Some(MeasuredFrames { pid, frames: all.iter().skip(skip).copied().collect(), now, frequency })
    }

    /// Czy proces ma okno gry (wynik pamietany przez `GAME_CHECK_TTL`).
    fn is_game(&mut self, pid: u32) -> bool {
        let now = Instant::now();
        self.game_windows.retain(|_, (_, checked)| now.duration_since(*checked) < GAME_CHECK_TTL);
        self.game_windows.entry(pid).or_insert_with(|| (has_game_window(pid), now)).0
    }

    fn process_name(&mut self, pid: u32) -> String {
        self.names.entry(pid).or_insert_with(|| process_exe_name(pid).unwrap_or_else(|| format!("PID {pid}"))).clone()
    }
}

fn even_out_measured(frames: &mut [(i64, f32)]) {
    let times: Vec<f32> = frames.iter().map(|(_, ms)| *ms).collect();
    for (frame, (ms, _)) in frames.iter_mut().zip(even_out_generated(&times)) {
        frame.1 = ms;
    }
}

/// Klatki do nagrania sesji - czytane z tego samego bufora co karty.
impl crate::recording::FrameSource for FpsMonitor {
    fn game(&self) -> Option<(u32, String)> {
        let pid = self.last_measured?;
        Some((pid, self.names.get(&pid).cloned().unwrap_or_else(|| format!("PID {pid}"))))
    }

    fn frames_since(&self, pid: u32, after: i64) -> Vec<(i64, f32)> {
        let Ok(log) = self.frame_log.lock() else { return Vec::new() };
        let Some(process) = log.processes.get(&pid) else { return Vec::new() };
        let new = process.frames.iter().rev().take_while(|(t, _)| *t > after).count();
        process.frames.iter().skip(process.frames.len() - new).copied().collect()
    }

    fn now(&self) -> i64 {
        let mut now = 0i64;
        let _ = unsafe { QueryPerformanceCounter(&mut now) };
        now
    }

    fn frequency(&self) -> f64 {
        self.frame_log.lock().map_or(1.0, |log| log.qpc_frequency)
    }

    fn is_running(&self, pid: u32) -> bool {
        process_running(pid)
    }
}

impl Drop for FpsMonitor {
    fn drop(&mut self) {
        // Zatrzymanie sesji konczy ProcessTrace w watku ETW.
        stop_session();
        unsafe {
            let _ = CloseTrace(self.trace);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn foreground_pid() -> Option<u32> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

/// Czy proces ma widoczne okno zajmujace caly monitor (gra na pelnym ekranie albo w oknie
/// bez ramki). Nie licza sie: zmaksymalizowane zwykle okno (z paskiem tytulu, nawet gdy pasek
/// zadan jest ukryty), pulpit (Progman explorera), okna ukryte przez DWM ("cloaked", np. TextInputHost)
/// oraz nakladki - okna narzedziowe, przezroczyste dla myszy albo nieaktywowalne (NVIDIA, Steam, Discord).
pub(crate) fn has_game_window(pid: u32) -> bool {
    struct Search {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        if owner == search.pid && unsafe { is_game_window(hwnd) } {
            search.found = true;
            return BOOL(0); // koniec szukania
        }
        BOOL(1)
    }
    let mut search = Search { pid, found: false };
    // EnumWindows zwraca blad, gdy callback przerwie szukanie - wynik jest w `found`.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(std::ptr::from_mut(&mut search) as isize)) };
    search.found
}

pub(crate) unsafe fn is_game_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || hwnd == GetShellWindow() {
            return false;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let cloaked_ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if cloaked_ok.is_ok() && cloaked != 0 {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if IsZoomed(hwnd).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let mut window = RECT::default();
        if GetWindowRect(hwnd, &mut window).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        if monitor.is_invalid() {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).as_bool() && covers(&window, &info.rcMonitor)
    }
}

/// Czy proces jeszcze dziala. Proces, ktorego nie da sie otworzyc, uznajemy za zakonczony.
pub(crate) fn process_running(pid: u32) -> bool {
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => handle,
            // Brak dostepu = proces istnieje (np. chroniony przez anti-cheat).
            Err(err) => return err.code() == ERROR_ACCESS_DENIED.to_hresult(),
        };
        let mut code = 0u32;
        let read = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        read.is_err() || code == STILL_ACTIVE.0 as u32
    }
}

/// Okno zakrywa caly prostokat monitora (moze wystawac poza niego).
fn covers(window: &RECT, monitor: &RECT) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

pub(crate) fn process_exe_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 512];
        let mut size = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_owned)
    }
}

/// Ile klatek wokol siebie decyduje, czy dziala generator klatek.
const GENERATED_CHUNK: usize = 240;
/// Klatka krotsza niz ta czesc zwyklej (90. percentyl) to klatka z generatora.
const GENERATED_RATIO: f32 = 0.3;
/// Jaka czesc klatek musi tak wygladac, zeby uznac, ze generator dziala.
const GENERATED_MIN_SHARE: f32 = 0.2;
/// Najwiecej klatek z generatora na jedna policzona przez gre (Multi Frame Generation x4).
const GENERATED_MAX_PER_FRAME: usize = 3;

/// Wyrownuje klatki z generatora (DLSS/FSR Frame Generation). Gra oddaje je seriami: policzona klatka
/// po np. 17 ms i zaraz za nia wygenerowana po 0,3 ms, a sterownik wyswietla je w rownych odstepach.
/// Czas serii jest dzielony po rowno. Wynik dla kazdej klatki: (czas w ms, czy policzyla ja gra).
/// Fragmenty bez takiego wzorca zostaja bez zmian.
pub fn even_out_generated(times: &[f32]) -> Vec<(f32, bool)> {
    let mut out: Vec<(f32, bool)> = times.iter().map(|ms| (*ms, true)).collect();
    // Prog liczony lokalnie - FPS w menu i w grze moga sie roznic kilkukrotnie.
    for start in (0..times.len()).step_by(GENERATED_CHUNK) {
        let end = (start + GENERATED_CHUNK).min(times.len());
        let around = &times[start.saturating_sub(GENERATED_CHUNK / 2)..(end + GENERATED_CHUNK / 2).min(times.len())];
        let mut sorted = around.to_vec();
        sorted.sort_by(f32::total_cmp);
        let limit = percentile(&sorted, 0.9).unwrap_or(0.0) * GENERATED_RATIO;
        let short = sorted.partition_point(|ms| *ms < limit);
        if short as f32 >= sorted.len() as f32 * GENERATED_MIN_SHARE {
            for (ms, real) in &mut out[start..end] {
                *real = *ms >= limit;
            }
        }
    }
    let mut start = 0;
    while start < out.len() {
        let generated = out[start + 1..].iter().take(GENERATED_MAX_PER_FRAME).take_while(|(_, real)| !real).count();
        let group = &mut out[start..=start + generated];
        // Seria zaczyna sie od policzonej klatki, takze gdy jej poczatek wypadl poza zakres.
        group[0].1 = true;
        let mean = group.iter().map(|(ms, _)| ms).sum::<f32>() / group.len() as f32;
        for frame in group {
            frame.0 = mean;
        }
        start += generated + 1;
    }
    out
}

/// Percentyl `p` (0..1) z posortowanej listy czasow klatek.
pub fn percentile(sorted: &[f32], p: f64) -> Option<f32> {
    let index = ((sorted.len() as f64 * p).ceil() as usize).max(1) - 1;
    sorted.get(index.min(sorted.len().saturating_sub(1))).copied()
}

/// Statystyki z listy klatek (znacznik QPC, czas klatki ms):
/// - FPS i czas klatki: srednia z ostatniej sekundy,
/// - sredni FPS: 1000 / sredni czas klatki w oknie `window_s`,
/// - 1% / 0.1% low: FPS przy 99. / 99.9. percentylu czasu klatki w tym samym oknie
///   (definicja "percentylowa", jak w MSI Afterburner i CapFrameX "P1").
///
/// Okna liczone sa od ostatniej odebranej klatki, a nie od `now` - ETW dostarcza zdarzenia
/// z opoznieniem, ktore inaczej zanizaloby FPS. Gdy gra przestaje prezentowac, proces po
/// `ACTIVE_TIMEOUT_S` wypada z pomiaru, wiec stara wartosc nie wisi w nieskonczonosc.
fn compute_stats(frames: &[(i64, f32)], now: i64, frequency: f64, window_s: f64) -> FpsReading {
    let end = frames.last().map_or(now, |(t, _)| *t);
    let since = |seconds: f64| end - (seconds * frequency) as i64;
    // Okna (koniec - N s, koniec] - klatka dokladnie na granicy nalezy juz do poprzedniego okna.
    let recent: Vec<f32> = frames.iter().filter(|(t, _)| *t > since(CURRENT_WINDOW_S)).map(|(_, ms)| *ms).collect();
    let mut window: Vec<f32> = frames.iter().filter(|(t, _)| *t > since(window_s)).map(|(_, ms)| *ms).collect();

    let mean = |v: &[f32]| (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32);
    let frame_time_ms = mean(&recent);
    let window_mean = mean(&window);
    window.sort_by(f32::total_cmp);
    let to_fps = |ms: Option<f32>| ms.filter(|ms| *ms > 0.0).map(|ms| 1000.0 / ms);

    FpsReading {
        fps: to_fps(frame_time_ms),
        avg_fps: to_fps(window_mean),
        low1_fps: to_fps(percentile(&window, 0.99)),
        low01_fps: to_fps(percentile(&window, 0.999)),
        frame_time_ms,
        recent_frames: frames.iter().rev().take(FRAME_GRAPH_LEN).rev().map(|(_, ms)| *ms).collect(),
        process: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_match_known_frame_series() {
        let frequency = 1000.0; // 1 tik = 1 ms
        // 1000 klatek po 10 ms (100 FPS) i 20 klatek po 50 ms (zaciecia, ~2% klatek).
        let mut frames = Vec::new();
        let mut t = 0i64;
        for _ in 0..1000 {
            t += 10;
            frames.push((t, 10.0));
        }
        for _ in 0..20 {
            t += 50;
            frames.push((t, 50.0));
        }
        let reading = compute_stats(&frames, t, frequency, 60.0);
        let avg = reading.avg_fps.unwrap();
        assert!((avg - 1000.0 / (11000.0 / 1020.0)).abs() < 0.01);
        // 99. percentyl czasu klatki trafia w zaciecia 50 ms -> 1% low = 20 FPS.
        assert!((reading.low1_fps.unwrap() - 20.0).abs() < 0.01);
        // Ostatnia sekunda to same zaciecia (20 x 50 ms) -> biezacy FPS = 20.
        assert!((reading.fps.unwrap() - 20.0).abs() < 0.01);
        assert!((reading.frame_time_ms.unwrap() - 50.0).abs() < 0.01);
        assert_eq!(reading.recent_frames.len(), FRAME_GRAPH_LEN);
    }

    #[test]
    fn only_windows_covering_the_monitor_count_as_games() {
        let monitor = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        // Okno bez ramki dokladnie na monitorze.
        assert!(covers(&monitor, &monitor));
        // Zmaksymalizowane okno z widocznym paskiem zadan - nie siega dolu ekranu.
        assert!(!covers(&RECT { left: -8, top: -8, right: 2568, bottom: 1400 }, &monitor));
        // Okno na drugim monitorze.
        assert!(!covers(&monitor, &RECT { left: 2560, top: 0, right: 5120, bottom: 1440 }));
    }

    #[test]
    fn delivery_delay_does_not_lower_fps() {
        let frequency = 1000.0;
        // 2 s rownych klatek po 10 ms, ale odczyt 700 ms po ostatniej (spozniona paczka ETW).
        let frames: Vec<(i64, f32)> = (1..=200).map(|i| (i * 10, 10.0)).collect();
        let reading = compute_stats(&frames, 2000 + 700, frequency, 10.0);
        assert!((reading.fps.unwrap() - 100.0).abs() < 0.01);
    }

    #[test]
    fn generated_frames_are_evened_out_and_marked() {
        // DLSS Frame Generation x2 z jednym zacieciem 100 ms.
        let mut times: Vec<f32> = (0..400).map(|i| if i % 2 == 0 { 17.0 } else { 0.4 }).collect();
        times[200] = 100.0;
        let out = even_out_generated(&times);
        assert!((out[10].0 - 8.7).abs() < 0.01 && (out[11].0 - 8.7).abs() < 0.01);
        assert!((out[200].0 - 50.2).abs() < 0.01 && (out[202].0 - 8.7).abs() < 0.01);
        assert_eq!(out.iter().filter(|(_, real)| *real).count(), 200);
        assert!((out.iter().map(|(ms, _)| ms).sum::<f32>() - times.iter().sum::<f32>()).abs() < 0.1);
        // x4: jedna policzona i trzy wygenerowane.
        let times: Vec<f32> = (0..400).map(|i| if i % 4 == 0 { 20.0 } else { 0.4 }).collect();
        assert_eq!(even_out_generated(&times).iter().filter(|(_, real)| *real).count(), 100);
    }

    #[test]
    fn frames_without_a_generator_stay_untouched() {
        let times: Vec<f32> = (0..500).map(|i| if i % 50 == 0 { 60.0 } else { 7.0 + (i % 3) as f32 }).collect();
        assert!(even_out_generated(&times).iter().zip(&times).all(|((ms, real), raw)| *real && ms == raw));
        assert!(even_out_generated(&[]).is_empty());
    }

    #[test]
    fn long_gaps_are_not_frames() {
        let mut log = FrameLog { qpc_frequency: 1000.0, ..Default::default() };
        log.record_present(7, 0, PresentSource::Api);
        log.record_present(7, 5000, PresentSource::Api); // 5 s przerwy - gra w tle
        log.record_present(7, 5016, PresentSource::Api);
        assert_eq!(log.processes[&7].frames.len(), 1);
    }

    #[test]
    fn kernel_presents_count_only_without_api_events() {
        let mut log = FrameLog { qpc_frequency: 1000.0, ..Default::default() };
        // Gra Vulkan: same zdarzenia DxgKrnl co 10 ms.
        for t in (0..=100).step_by(10) {
            log.record_present(1, t, PresentSource::Kernel);
        }
        assert_eq!(log.processes[&1].frames.len(), 10);
        // Gra DirectX: kazda klatka z DXGI i z DxgKrnl - liczona raz.
        for t in (0..=100).step_by(10) {
            log.record_present(2, t, PresentSource::Api);
            log.record_present(2, t + 1, PresentSource::Kernel);
        }
        let frames = &log.processes[&2].frames;
        assert_eq!(frames.len(), 10);
        assert!(frames.iter().all(|(_, ms)| (*ms - 10.0).abs() < 0.01));
    }
}

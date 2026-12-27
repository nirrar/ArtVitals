//! Tryb demo (tylko build debug): realistyczne, plynnie zmieniajace sie odczyty zamiast czujnikow.
//!
//! Wlaczany zmienna `ARTVITALS_DEMO=1` - do zrzutow ekranu do README (wszystkie karty wypelnione,
//! bez gry i bez uprawnien administratora). Wartosci odpowiadaja typowemu PC do gier w trakcie gry
//! (i5-14600KF, RTX 4070 Ti, 32 GB RAM). Historia jest wypelniana od razu, zeby wykresy byly pelne.

use std::time::{Duration, Instant};

use super::fans::{FanKind, FanReading, FanSnapshot};
use super::{SensorData, SensorHub, fps};
use crate::metrics::{GpuLimit, Metric};

pub fn enabled() -> bool {
    std::env::var_os("ARTVITALS_DEMO").is_some()
}

/// Gladki "szum": suma kilku sinusow o niewspolmiernych okresach (bez generatora losowego).
fn wave(t: f32, seed: f32) -> f32 {
    ((t * 0.31 + seed).sin() * 0.5 + (t * 0.83 + seed * 1.7).sin() * 0.3 + (t * 2.1 + seed * 2.3).sin() * 0.2)
        .clamp(-1.0, 1.0)
}

/// Odczyty wszystkich metryk w chwili `t` (s).
fn values_at(t: f32) -> [(Metric, f32); Metric::ALL.len()] {
    let fps = 142.0 + 12.0 * wave(t, 1.0);
    [
        (Metric::CpuLoad, 34.0 + 9.0 * wave(t, 2.0)),
        (Metric::CpuTemp, 61.0 + 4.0 * wave(t, 3.0)),
        (Metric::CpuClock, 5280.0 + 60.0 * wave(t, 4.0)),
        (Metric::CpuPower, 96.0 + 18.0 * wave(t, 5.0)),
        (Metric::CpuVoltage, 1232.0 + 14.0 * wave(t, 26.0)),
        (Metric::WheaErrors, 0.0),
        (Metric::GpuLoad, 93.0 + 5.0 * wave(t, 6.0)),
        (Metric::GpuTemp, 64.0 + 2.0 * wave(t, 7.0)),
        (Metric::GpuHotspot, 76.0 + 3.0 * wave(t, 8.0)),
        (Metric::GpuMemTemp, 72.0 + 2.0 * wave(t, 9.0)),
        (Metric::GpuClock, 2790.0 + 35.0 * wave(t, 10.0)),
        (Metric::GpuMemClock, 10501.0),
        (Metric::GpuPower, 248.0 + 22.0 * wave(t, 11.0)),
        (Metric::GpuVoltage, 985.0 + 10.0 * wave(t, 27.0)),
        (Metric::GpuLimit, if wave(t, 11.0) > 0.0 { GpuLimit::Power } else { GpuLimit::Voltage }.value()),
        (Metric::GpuFan, 54.0 + 3.0 * wave(t, 12.0)),
        (Metric::VramUsage, VRAM_USED_MB / VRAM_TOTAL_MB * 100.0),
        (Metric::Fps, fps),
        (Metric::FpsAvg, 139.0 + 2.0 * wave(t, 13.0)),
        (Metric::FpsLow1, 104.0 + 4.0 * wave(t, 14.0)),
        (Metric::FpsLow01, 87.0 + 4.0 * wave(t, 15.0)),
        (Metric::FrameTime, 1000.0 / fps),
        (Metric::RamUsage, RAM_USED_GB / RAM_TOTAL_GB * 100.0),
        (Metric::RamUsed, RAM_USED_GB),
        (Metric::FanSpeed, 2650.0 + 40.0 * wave(t, 16.0)),
        // Gra doczytuje dane w tle, a w sieci leci rozmowa glosowa i aktualizacja.
        (Metric::DiskRead, (140.0 + 120.0 * wave(t, 21.0)).max(0.0)),
        (Metric::DiskWrite, (6.0 + 5.0 * wave(t, 22.0)).max(0.0)),
        (Metric::DiskActive, (22.0 + 15.0 * wave(t, 23.0)).max(0.0)),
        (Metric::NetDown, (310.0 + 140.0 * wave(t, 24.0)).max(0.0)),
        (Metric::Status, 0.0),
        (Metric::NetUp, (4.5 + 2.0 * wave(t, 25.0)).max(0.0)),
    ]
}

const VRAM_USED_MB: f32 = 9420.0;
const VRAM_TOTAL_MB: f32 = 12282.0;
const RAM_USED_GB: f32 = 15.4;
const RAM_TOTAL_GB: f32 = 31.8;

fn fans_at(t: f32) -> FanSnapshot {
    let fan = |id: &str, name: &str, kind, rpm: f32, duty: f32| FanReading {
        id: id.to_owned(),
        name: name.to_owned(),
        kind,
        rpm: Some(rpm),
        duty_pct: Some(duty),
    };
    FanSnapshot {
        fans: vec![
            fan("demo:pump", "Pump", FanKind::Pump, 2650.0 + 40.0 * wave(t, 16.0), 70.0),
            fan("demo:aio1", "Radiator 1", FanKind::AioFan, 1180.0 + 30.0 * wave(t, 17.0), 48.0),
            fan("demo:aio2", "Radiator 2", FanKind::AioFan, 1165.0 + 30.0 * wave(t, 18.0), 48.0),
            fan("demo:sys1", "Rear exhaust", FanKind::Board, 940.0 + 20.0 * wave(t, 19.0), 40.0),
        ],
        liquid_temp_c: Some(33.4 + 0.3 * wave(t, 20.0)),
    }
}

/// Czasy klatek (ms) konczace sie w chwili `t` - z rzadkimi skokami jak w prawdziwej grze.
fn frame_times_at(t: f32) -> Vec<f32> {
    (0..fps::FRAME_GRAPH_LEN)
        .map(|i| {
            let ft = t - (fps::FRAME_GRAPH_LEN - i) as f32 / 140.0;
            let spike = if (ft * 3.7).sin() > 0.995 { 5.0 } else { 0.0 };
            1000.0 / (142.0 + 12.0 * wave(ft, 1.0)) + 0.35 * (ft * 47.0).sin() + spike
        })
        .collect()
}

fn store(data: &mut SensorData, t: f32, history_len: usize) {
    for (metric, value) in values_at(t) {
        data.push(metric, Some(value), history_len);
    }
    data.vram_used_mb = Some(VRAM_USED_MB);
    data.vram_total_mb = Some(VRAM_TOTAL_MB);
    data.ram_total_gb = Some(RAM_TOTAL_GB);
    data.fans = fans_at(t);
    data.gpu_fan_rpm = Some(1480.0 + 40.0 * wave(t, 12.0));
    data.frame_times = frame_times_at(t).into_iter().collect();
    data.fps_process = Some("game.exe".to_owned());
    data.disks = vec!["0 C:".to_owned(), "1 D:".to_owned()];
    data.net_adapters = vec!["Ethernet".to_owned()];
}

/// Klatki do nagrania w trybie demo: ten sam przebieg FPS co na kartach, z rzadkimi zacieciami.
struct DemoFrames {
    start: Instant,
}

impl crate::recording::FrameSource for DemoFrames {
    fn game(&self) -> Option<(u32, String)> {
        Some((1, "game.exe".to_owned()))
    }

    /// Znaczniki w mikrosekundach od startu programu. Klatki zawsze od zera, zeby kolejne
    /// wywolania dawaly ten sam ciag.
    fn frames_since(&self, _pid: u32, after: i64) -> Vec<(i64, f32)> {
        let now = self.now();
        let (mut stamp, mut index, mut frames) = (0i64, 0u32, Vec::new());
        loop {
            let t = stamp as f32 / 1e6;
            let spike = if index % 977 == 976 { 28.0 } else { 0.0 };
            let ms = 1000.0 / (142.0 + 12.0 * wave(t, 1.0)) + 0.9 * (index as f32 * 1.7).sin() + spike;
            stamp += (ms * 1000.0) as i64;
            index += 1;
            if stamp > now {
                return frames;
            }
            if stamp > after {
                frames.push((stamp, ms));
            }
        }
    }

    fn now(&self) -> i64 {
        self.start.elapsed().as_micros() as i64
    }

    fn frequency(&self) -> f64 {
        1e6
    }

    fn is_running(&self, _pid: u32) -> bool {
        true
    }
}

impl SensorHub {
    /// Petla trybu demo zamiast prawdziwych czujnikow.
    pub(super) fn run_demo(self, ctx: eframe::egui::Context) {
        log::info!("Tryb demo: odczyty symulowane (ARTVITALS_DEMO)");
        let interval_s = self.interval_ms.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0;
        {
            let history_len = self.history_len.load(std::sync::atomic::Ordering::Relaxed).max(2);
            let mut data = self.lock();
            data.gpu_name = Some("NVIDIA GeForce RTX 4070 Ti".to_owned());
            for i in 0..history_len {
                store(&mut data, -((history_len - i) as f32) * interval_s, history_len);
            }
        }
        let start = Instant::now();
        while !self.stop.load(std::sync::atomic::Ordering::Relaxed) {
            let history_len = self.history_len.load(std::sync::atomic::Ordering::Relaxed).max(2);
            store(&mut self.lock(), start.elapsed().as_secs_f32(), history_len);
            self.record_tick(Some(&DemoFrames { start }), &ctx);
            ctx.request_repaint();
            let interval = self.interval_ms.load(std::sync::atomic::Ordering::Relaxed);
            let read = Instant::now();
            while read.elapsed() < Duration::from_millis(interval) && !self.recorder.needs_tick() {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

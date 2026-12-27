//! Ocena "czy wszystko dziala dobrze" dla karty "Status".
//!
//! Sprawdza biezace odczyty: temperatury i dysk wedlug domyslnych progow metryk, pamiec, bledy sprzetowe
//! i zaciecia (1% low duzo nizsze od sredniej). Brak odczytu nie jest problemem.
//! Dodatkowo mowi, co teraz ogranicza FPS.

use crate::i18n::tr;
use crate::metrics::{GpuLimit, Metric};
use crate::sensors::SensorData;

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub critical: bool,
    pub text: String,
}

/// Zajetosc pamieci, od ktorej gra moze zaczac doczytywac dane z wolniejszej pamieci.
const MEMORY_WARN_PCT: f32 = 92.0;
const MEMORY_CRIT_PCT: f32 = 97.0;
/// 1% low ponizej tej czesci sredniego FPS to juz wyczuwalne zaciecia.
const STUTTER_RATIO: f32 = 0.45;
/// Obciazenie GPU, od ktorego to karta wyznacza FPS.
const GPU_LIMIT_PCT: f32 = 95.0;

/// Problemy od najwazniejszego; pusta lista = wszystko w porzadku.
pub fn problems(data: &SensorData) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut check = |metric: Metric, (warn, crit): (f32, f32)| {
        if let Some(value) = data.value(metric).filter(|v| *v >= warn) {
            let text = format!("{} {}", metric.short_label(), metric.display_text(value));
            problems.push(Problem { critical: value >= crit, text });
        }
    };
    for metric in [
        Metric::WheaErrors,
        Metric::CpuTemp,
        Metric::GpuTemp,
        Metric::GpuHotspot,
        Metric::GpuMemTemp,
    ] {
        // Karta ostrzega dopiero blisko progu krytycznego - same wysokie temperatury w grze to norma.
        let (warn, crit) = metric.default_thresholds();
        check(metric, (warn + (crit - warn) * 0.5, crit));
    }
    check(Metric::VramUsage, (MEMORY_WARN_PCT, MEMORY_CRIT_PCT));
    check(Metric::RamUsage, (MEMORY_WARN_PCT, MEMORY_CRIT_PCT));
    let limit = data.value(Metric::GpuLimit).map(GpuLimit::from_value);
    if limit == Some(GpuLimit::Thermal) {
        problems.push(Problem { critical: false, text: tr("GPU zwalnia przez temperaturę", "GPU slowed by heat").to_owned() });
    }
    if let (Some(avg), Some(low)) = (data.value(Metric::FpsAvg), data.value(Metric::FpsLow1))
        && low < avg * STUTTER_RATIO
    {
        problems.push(Problem { critical: false, text: format!("{} · 1% low {low:.0}", tr("Zacięcia", "Stutter")) });
    }
    problems.sort_by_key(|p| !p.critical);
    problems
}

/// Co ogranicza FPS; `None`, gdy nie ma mierzonej gry albo obciazenia GPU.
pub fn limited_by(data: &SensorData) -> Option<&'static str> {
    data.value(Metric::Fps)?;
    Some(if data.value(Metric::GpuLoad)? >= GPU_LIMIT_PCT {
        match data.value(Metric::GpuLimit).map(GpuLimit::from_value) {
            Some(GpuLimit::Power) => tr("FPS ogranicza GPU: limit mocy", "FPS limited by the GPU: power"),
            Some(GpuLimit::Voltage) => tr("FPS ogranicza GPU: limit napięcia", "FPS limited by the GPU: voltage"),
            Some(GpuLimit::Thermal) => tr("FPS ogranicza GPU: temperatura", "FPS limited by the GPU: heat"),
            _ => tr("FPS ogranicza karta graficzna", "FPS limited by the GPU"),
        }
    } else {
        tr("FPS ogranicza CPU lub limit FPS", "FPS limited by the CPU or a cap")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(values: &[(Metric, f32)]) -> SensorData {
        let mut data = SensorData::default();
        for (metric, value) in values {
            data.current[metric.index()] = Some(*value);
        }
        data
    }

    #[test]
    fn healthy_or_unknown_readings_give_no_problems() {
        assert!(problems(&data(&[])).is_empty());
        let good = data(&[(Metric::CpuTemp, 72.0), (Metric::GpuTemp, 70.0), (Metric::FpsAvg, 200.0), (Metric::FpsLow1, 140.0), (Metric::WheaErrors, 0.0)]);
        assert!(problems(&good).is_empty());
    }

    #[test]
    fn critical_problem_comes_first() {
        let bad = data(&[(Metric::CpuTemp, 85.0), (Metric::VramUsage, 98.0), (Metric::FpsAvg, 200.0), (Metric::FpsLow1, 50.0)]);
        let found = problems(&bad);
        assert_eq!(found.len(), 3);
        assert!(found[0].critical && found[0].text.starts_with("VRAM"));
        assert!(problems(&data(&[(Metric::WheaErrors, 1.0)]))[0].critical);
    }

    #[test]
    fn bottleneck_needs_a_running_game() {
        assert_eq!(limited_by(&data(&[(Metric::GpuLoad, 99.0)])), None);
        assert!(limited_by(&data(&[(Metric::GpuLoad, 99.0), (Metric::Fps, 90.0)])).is_some());
        let power = data(&[(Metric::GpuLoad, 99.0), (Metric::Fps, 90.0), (Metric::GpuLimit, GpuLimit::Power.value())]);
        assert!(limited_by(&power).is_some_and(|text| text.ends_with("limit mocy")) && problems(&power).is_empty());
        assert_eq!(problems(&data(&[(Metric::GpuLimit, GpuLimit::Thermal.value())])).len(), 1);
    }
}

//! Katalog metryk, ktore overlay potrafi wyswietlic.
//!
//! Kazda metryka ma stale metadane (nazwa, jednostka, zakres skali, domyslne progi, podzespol).
//! Zakres skali sluzy do normalizacji wykresow i wskaznikow do przedzialu 0..1.
//! Zegary nie maja progow kolorow (wysoki zegar to nic zlego) - patrz `has_thresholds`.
//! Nazwy metryk tlumaczone przez `i18n::tr` (krotkie etykiety kart i jednostki sa wspolne).
//! Zaleznosci: serde (nazwa metryki zapisywana w config.toml).

use serde::{Deserialize, Serialize};

use crate::i18n::tr;

/// Podzespol, z ktorego pochodzi metryka - karta laczy tylko metryki jednego podzespolu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Gpu,
    /// Pamiec operacyjna (RAM).
    Memory,
    /// Wentylatory plyty i AIO.
    Cooling,
    /// Klatki mierzonej gry (FPS, czas klatki).
    Game,
    /// Dyski (transfer, aktywnosc) - wybrany dysk albo suma wszystkich.
    Storage,
    /// Siec (pobieranie, wysylanie) - wybrana karta albo suma kart fizycznych.
    Network,
    /// Ocena calego komputera (karta "Status").
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    CpuLoad,
    CpuTemp,
    CpuClock,
    CpuPower,
    /// Napiecie rdzenia zadane przez procesor (VID), mV.
    CpuVoltage,
    /// Bledy sprzetowe WHEA od startu programu (CPU, RAM, PCIe).
    WheaErrors,
    GpuLoad,
    GpuTemp,
    GpuHotspot,
    GpuMemTemp,
    GpuClock,
    GpuMemClock,
    GpuPower,
    /// Napiecie rdzenia GPU, mV.
    GpuVoltage,
    /// Co ogranicza zegar GPU - numer z `GpuLimit`, wyswietlany jako slowo.
    GpuLimit,
    GpuFan,
    VramUsage,
    Fps,
    FpsAvg,
    FpsLow1,
    FpsLow01,
    FrameTime,
    RamUsage,
    RamUsed,
    /// Obroty wentylatorow i AIO - karta "Wentylatory" pokazuje wszystkie, wartosc = najszybszy.
    FanSpeed,
    DiskRead,
    DiskWrite,
    /// Czas aktywnosci dysku w procentach (jak w Menedzerze zadan).
    DiskActive,
    NetDown,
    NetUp,
    /// Liczba wykrytych problemow (`health::problems`) - tylko dla karty "Status".
    Status,
}

impl Metric {
    pub const ALL: [Metric; 31] = [
        Metric::CpuLoad,
        Metric::CpuTemp,
        Metric::CpuClock,
        Metric::CpuPower,
        Metric::CpuVoltage,
        Metric::WheaErrors,
        Metric::GpuLoad,
        Metric::GpuTemp,
        Metric::GpuHotspot,
        Metric::GpuMemTemp,
        Metric::GpuClock,
        Metric::GpuMemClock,
        Metric::GpuPower,
        Metric::GpuVoltage,
        Metric::GpuLimit,
        Metric::GpuFan,
        Metric::VramUsage,
        Metric::Fps,
        Metric::FpsAvg,
        Metric::FpsLow1,
        Metric::FpsLow01,
        Metric::FrameTime,
        Metric::RamUsage,
        Metric::RamUsed,
        Metric::FanSpeed,
        Metric::DiskRead,
        Metric::DiskWrite,
        Metric::DiskActive,
        Metric::NetDown,
        Metric::NetUp,
        Metric::Status,
    ];

    /// Pozycja w `ALL` - indeks w tablicach odczytow czujnikow.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).expect("kazda metryka jest w ALL")
    }

    /// Stala nazwa metryki, jak w config.toml (np. `cpu_load`) - naglowki CSV i klucze raportu.
    pub fn key(self) -> String {
        toml::Value::try_from(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }

    pub fn device(self) -> Device {
        match self {
            Metric::CpuLoad
            | Metric::CpuTemp
            | Metric::CpuClock
            | Metric::CpuPower
            | Metric::CpuVoltage
            | Metric::WheaErrors => Device::Cpu,
            Metric::Fps | Metric::FpsAvg | Metric::FpsLow1 | Metric::FpsLow01 | Metric::FrameTime => Device::Game,
            Metric::RamUsage | Metric::RamUsed => Device::Memory,
            Metric::FanSpeed => Device::Cooling,
            Metric::DiskRead | Metric::DiskWrite | Metric::DiskActive => Device::Storage,
            Metric::NetDown | Metric::NetUp => Device::Network,
            Metric::Status => Device::System,
            _ => Device::Gpu,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Metric::CpuLoad => tr("Obciążenie CPU", "CPU load"),
            Metric::CpuTemp => tr("Temperatura CPU", "CPU temperature"),
            Metric::CpuClock => tr("Zegar CPU", "CPU clock"),
            Metric::CpuPower => tr("Pobór mocy CPU", "CPU power"),
            Metric::CpuVoltage => tr("Napięcie CPU (VID)", "CPU voltage (VID)"),
            Metric::WheaErrors => tr("Błędy sprzętowe (WHEA)", "Hardware errors (WHEA)"),
            Metric::GpuLoad => tr("Obciążenie GPU", "GPU load"),
            Metric::GpuTemp => tr("Temperatura GPU", "GPU temperature"),
            Metric::GpuHotspot => tr("Hotspot GPU", "GPU hotspot"),
            Metric::GpuMemTemp => tr("Temperatura pamięci GPU", "GPU memory temperature"),
            Metric::GpuClock => tr("Zegar GPU", "GPU clock"),
            Metric::GpuMemClock => tr("Zegar pamięci GPU", "GPU memory clock"),
            Metric::GpuPower => tr("Pobór mocy GPU", "GPU power"),
            Metric::GpuVoltage => tr("Napięcie GPU", "GPU voltage"),
            Metric::GpuLimit => tr("Co ogranicza GPU", "GPU limited by"),
            Metric::GpuFan => tr("Wentylator GPU", "GPU fan"),
            Metric::VramUsage => tr("Zajętość VRAM", "VRAM usage"),
            Metric::Fps => "FPS",
            Metric::FpsAvg => tr("Średni FPS", "Average FPS"),
            Metric::FpsLow1 => "1% low FPS",
            Metric::FpsLow01 => "0.1% low FPS",
            Metric::FrameTime => tr("Czas klatki", "Frame time"),
            Metric::RamUsage => tr("Zajętość RAM", "RAM usage"),
            Metric::RamUsed => tr("Użyta pamięć RAM", "RAM used"),
            Metric::FanSpeed => tr("Wentylatory i AIO", "Fans & AIO"),
            Metric::DiskRead => tr("Odczyt z dysku", "Disk read"),
            Metric::DiskWrite => tr("Zapis na dysk", "Disk write"),
            Metric::DiskActive => tr("Aktywność dysku", "Disk activity"),
            Metric::NetDown => tr("Pobieranie (sieć)", "Network download"),
            Metric::NetUp => tr("Wysyłanie (sieć)", "Network upload"),
            Metric::Status => tr("Status komputera", "System status"),
        }
    }

    /// Krotka etykieta wyswietlana na karcie.
    pub fn short_label(self) -> &'static str {
        match self {
            Metric::CpuLoad => "CPU",
            Metric::CpuTemp => "CPU TEMP",
            Metric::CpuClock => "CPU CLK",
            Metric::CpuPower => "CPU PWR",
            Metric::CpuVoltage => "CPU VID",
            Metric::WheaErrors => "WHEA",
            Metric::GpuLoad => "GPU",
            Metric::GpuTemp => "GPU TEMP",
            Metric::GpuHotspot => "HOTSPOT",
            Metric::GpuMemTemp => "VRAM TEMP",
            Metric::GpuClock => "GPU CLK",
            Metric::GpuMemClock => "MEM CLK",
            Metric::GpuPower => "GPU PWR",
            Metric::GpuVoltage => "GPU VOLT",
            Metric::GpuLimit => "GPU LIMIT",
            Metric::GpuFan => "FAN",
            Metric::VramUsage => "VRAM",
            Metric::Fps => "FPS",
            Metric::FpsAvg => "AVG",
            Metric::FpsLow1 => "1% LOW",
            Metric::FpsLow01 => "0.1% LOW",
            Metric::FrameTime => "FRAME TIME",
            Metric::RamUsage => "RAM",
            Metric::RamUsed => "RAM GB",
            Metric::FanSpeed => "FANS",
            Metric::DiskRead => "DISK READ",
            Metric::DiskWrite => "DISK WRITE",
            Metric::DiskActive => "DISK",
            Metric::NetDown => "DOWN",
            Metric::NetUp => "UP",
            Metric::Status => "STATUS",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Metric::CpuTemp | Metric::GpuTemp | Metric::GpuHotspot | Metric::GpuMemTemp => "°C",
            Metric::CpuClock | Metric::GpuClock | Metric::GpuMemClock => " MHz",
            Metric::CpuPower | Metric::GpuPower => " W",
            Metric::CpuVoltage | Metric::GpuVoltage => " mV",
            Metric::Fps | Metric::FpsAvg | Metric::FpsLow1 | Metric::FpsLow01 | Metric::WheaErrors | Metric::GpuLimit | Metric::Status => "",
            Metric::FrameTime => " ms",
            Metric::RamUsed => " GB",
            Metric::FanSpeed => " RPM",
            Metric::DiskRead | Metric::DiskWrite => " MB/s",
            Metric::NetDown | Metric::NetUp => " Mb/s",
            _ => "%",
        }
    }

    /// Zakres skali (min, max) uzywany do normalizacji wartosci.
    pub fn range(self) -> (f32, f32) {
        match self {
            // Ponizej ~25 C czujniki praktycznie nie schodza, wiec skala od 20 lepiej wykorzystuje wykres.
            Metric::CpuTemp | Metric::GpuTemp => (20.0, 100.0),
            Metric::GpuHotspot | Metric::GpuMemTemp => (20.0, 110.0),
            Metric::CpuClock => (0.0, 6000.0),
            Metric::GpuClock => (0.0, 3200.0),
            // GDDR6X/GDDR7 raportuja efektywny zegar rzedu 10-16 GHz.
            Metric::GpuMemClock => (0.0, 16000.0),
            Metric::CpuPower => (0.0, 300.0),
            Metric::GpuPower => (0.0, 450.0),
            // Ponizej 500 mV uklady nie pracuja - wezszy zakres lepiej pokazuje wahania.
            Metric::CpuVoltage => (500.0, 1600.0),
            Metric::GpuVoltage => (500.0, 1200.0),
            Metric::WheaErrors | Metric::Status => (0.0, 10.0),
            Metric::GpuLimit => (0.0, 5.0),
            Metric::Fps | Metric::FpsAvg | Metric::FpsLow1 | Metric::FpsLow01 => (0.0, 240.0),
            Metric::FrameTime => (0.0, 50.0),
            // Skala stala (typowy PC do gier); wykres i tak pokazuje zmiany, procent jest w RamUsage.
            Metric::RamUsed => (0.0, 64.0),
            Metric::FanSpeed => (0.0, 3000.0),
            // Transfer nie ma naturalnego maksimum - skala pod typowy dysk SATA/NVMe przy
            // wczytywaniu gry i lacze 1 Gb/s.
            Metric::DiskRead | Metric::DiskWrite => (0.0, 1000.0),
            Metric::NetDown | Metric::NetUp => (0.0, 1000.0),
            _ => (0.0, 100.0),
        }
    }

    /// Czy metryka ma progi kolorow (zegary i napiecia nie maja - "za wysoko" zalezy od ukladu).
    pub fn has_thresholds(self) -> bool {
        !matches!(
            self,
            Metric::CpuClock
                | Metric::GpuClock
                | Metric::GpuMemClock
                | Metric::CpuVoltage
                | Metric::GpuVoltage
                | Metric::GpuLimit
                | Metric::RamUsed
                | Metric::FanSpeed
                | Metric::Status
        )
            && !self.is_throughput()
    }

    /// Czy wieksza wartosc jest gorsza (temperatura, obciazenie). Dla FPS jest odwrotnie -
    /// ostrzezenie pojawia sie, gdy wartosc SPADA ponizej progu.
    pub fn higher_is_worse(self) -> bool {
        !matches!(self, Metric::Fps | Metric::FpsAvg | Metric::FpsLow1 | Metric::FpsLow01)
    }

    /// Liczba miejsc po przecinku przy wyswietlaniu.
    pub fn decimals(self) -> usize {
        if matches!(self, Metric::FrameTime | Metric::RamUsed) { 1 } else { 0 }
    }

    /// Domyslne progi (ostrzezenie, krytyczny) w jednostkach metryki.
    /// Dla metryk bez progow - powyzej zakresu, wiec kolor nigdy sie nie zmienia.
    pub fn default_thresholds(self) -> (f32, f32) {
        match self {
            Metric::CpuLoad | Metric::GpuLoad => (75.0, 95.0),
            Metric::CpuTemp => (75.0, 90.0),
            Metric::GpuTemp => (72.0, 83.0),
            Metric::GpuHotspot => (85.0, 100.0),
            Metric::GpuMemTemp => (90.0, 100.0),
            Metric::CpuPower => (150.0, 220.0),
            Metric::GpuPower => (250.0, 320.0),
            // Stabilny komputer nie zglasza zadnych bledow - juz pierwszy jest krytyczny.
            Metric::WheaErrors => (1.0, 1.0),
            Metric::GpuFan => (80.0, 95.0),
            Metric::VramUsage => (80.0, 95.0),
            // FPS: ostrzezenie ponizej pierwszej wartosci, krytyczny ponizej drugiej.
            Metric::Fps | Metric::FpsAvg => (60.0, 30.0),
            Metric::FpsLow1 => (45.0, 25.0),
            Metric::FpsLow01 => (30.0, 20.0),
            Metric::FrameTime => (25.0, 40.0),
            Metric::RamUsage => (80.0, 92.0),
            // Dysk zajety caly czas = gra doczytuje dane (zaciecia przy wczytywaniu).
            Metric::DiskActive => (80.0, 95.0),
            // Ilosc GB zalezy od wielkosci pamieci - kolor ostrzezenia daje RamUsage.
            Metric::CpuClock
            | Metric::GpuClock
            | Metric::GpuMemClock
            | Metric::CpuVoltage
            | Metric::GpuVoltage
            | Metric::GpuLimit
            | Metric::RamUsed
            | Metric::FanSpeed
            | Metric::DiskRead
            | Metric::DiskWrite
            | Metric::NetDown
            | Metric::NetUp
            | Metric::Status => {
                let (_, max) = self.range();
                (max * 2.0, max * 2.0)
            }
        }
    }

    /// Czy wartosc jest slowem (numer stanu) - bez wykresu, sredniej i animacji miedzy wartosciami.
    pub fn is_state(self) -> bool {
        self == Metric::GpuLimit
    }

    /// Czy metryka jest zegarem (MHz) - zegary od 1 GHz wyswietlane sa w GHz.
    pub fn is_clock(self) -> bool {
        matches!(self, Metric::CpuClock | Metric::GpuClock | Metric::GpuMemClock)
    }

    /// Czy metryka jest transferem (dysk MB/s, siec Mb/s) - bez progow, z wlasnym formatem liczby.
    pub fn is_throughput(self) -> bool {
        matches!(self, Metric::DiskRead | Metric::DiskWrite | Metric::NetDown | Metric::NetUp)
    }

    /// Wartosc do wyswietlenia: (liczba, jednostka). Zegary od 1000 MHz w GHz
    /// (2 miejsca po przecinku, od 10 GHz - 1), ponizej 1 GHz w MHz.
    /// Transfer od 1000 w GB/s / Gb/s, ponizej 10 z jednym miejscem po przecinku.
    pub fn display(self, value: f32) -> (String, &'static str) {
        if self == Metric::GpuLimit {
            return (GpuLimit::from_value(value).label().to_owned(), "");
        }
        if self.is_clock() && value >= 1000.0 {
            let ghz = value / 1000.0;
            let decimals = if ghz >= 10.0 { 1 } else { 2 };
            return (format!("{ghz:.decimals$}"), " GHz");
        }
        if self.is_throughput() {
            if value >= 1000.0 {
                let unit = if self.device() == Device::Network { " Gb/s" } else { " GB/s" };
                return (format!("{:.2}", value / 1000.0), unit);
            }
            let decimals = if value < 10.0 { 1 } else { 0 };
            return (format!("{value:.decimals$}"), self.unit());
        }
        (format!("{value:.*}", self.decimals()), self.unit())
    }

    /// Jak `display`, ale jako jeden napis ("2.73 GHz", "45%").
    pub fn display_text(self, value: f32) -> String {
        let (number, unit) = self.display(value);
        format!("{number}{unit}")
    }

    pub fn normalize(self, value: f32) -> f32 {
        let (min, max) = self.range();
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }
}

/// Co ogranicza zegar karty graficznej.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuLimit {
    None = 0,
    /// Karta ma zapas: ogranicza procesor, limit FPS albo nic jej nie obciaza.
    Headroom = 1,
    Voltage = 2,
    Power = 3,
    Thermal = 4,
    Other = 5,
}

impl GpuLimit {
    pub const ALL: [GpuLimit; 6] =
        [GpuLimit::None, GpuLimit::Headroom, GpuLimit::Voltage, GpuLimit::Power, GpuLimit::Thermal, GpuLimit::Other];

    pub fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Nazwa w plikach CSV (niezalezna od jezyka).
    pub fn key(self) -> &'static str {
        match self {
            GpuLimit::None => "none",
            GpuLimit::Headroom => "headroom",
            GpuLimit::Voltage => "voltage",
            GpuLimit::Power => "power",
            GpuLimit::Thermal => "thermal",
            GpuLimit::Other => "other",
        }
    }

    pub fn from_value(value: f32) -> Self {
        Self::ALL.into_iter().find(|l| l.value() == value.round()).unwrap_or(GpuLimit::Other)
    }

    pub fn label(self) -> &'static str {
        match self {
            GpuLimit::None => tr("Brak", "None"),
            GpuLimit::Headroom => tr("Zapas", "Headroom"),
            GpuLimit::Voltage => tr("Napięcie", "Voltage"),
            GpuLimit::Power => tr("Moc", "Power"),
            GpuLimit::Thermal => tr("Temp.", "Temp."),
            GpuLimit::Other => tr("Inny", "Other"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_matches_position_in_all() {
        for (i, metric) in Metric::ALL.iter().enumerate() {
            assert_eq!(metric.index(), i);
        }
    }

    #[test]
    fn keys_match_config_names() {
        assert_eq!((Metric::CpuLoad.key(), Metric::FpsLow01.key()), ("cpu_load".to_owned(), "fps_low01".to_owned()));
    }

    #[test]
    fn fps_thresholds_point_downwards() {
        let (warn, crit) = Metric::Fps.default_thresholds();
        assert!(!Metric::Fps.higher_is_worse() && crit < warn);
        assert!(Metric::FrameTime.higher_is_worse());
    }

    #[test]
    fn clocks_switch_to_ghz_from_one_gigahertz() {
        assert_eq!(Metric::GpuClock.display_text(2730.0), "2.73 GHz");
        assert_eq!(Metric::GpuMemClock.display_text(10701.0), "10.7 GHz");
        assert_eq!(Metric::CpuClock.display_text(800.0), "800 MHz");
        assert_eq!(Metric::CpuLoad.display_text(45.0), "45%");
    }

    #[test]
    fn throughput_switches_to_giga_and_has_no_thresholds() {
        assert_eq!(Metric::NetDown.display_text(940.4), "940 Mb/s");
        assert_eq!(Metric::NetDown.display_text(1250.0), "1.25 Gb/s");
        assert_eq!(Metric::DiskRead.display_text(3500.0), "3.50 GB/s");
        assert_eq!(Metric::DiskWrite.display_text(0.42), "0.4 MB/s");
        assert!(!Metric::DiskRead.has_thresholds() && Metric::DiskActive.has_thresholds());
        assert_eq!(Metric::NetUp.device(), Device::Network);
    }

    #[test]
    fn clocks_never_change_color() {
        let (warn, _) = Metric::GpuClock.default_thresholds();
        assert!(warn > Metric::GpuClock.range().1);
        assert!(!Metric::GpuClock.has_thresholds() && Metric::GpuHotspot.has_thresholds());
    }

    #[test]
    fn gpu_limit_is_shown_as_a_word() {
        for limit in GpuLimit::ALL {
            assert_eq!(GpuLimit::from_value(limit.value()), limit);
        }
        assert_eq!(Metric::GpuLimit.display_text(GpuLimit::Power.value()), "Moc");
        assert!(!Metric::GpuLimit.has_thresholds() && Metric::GpuLimit.device() == Device::Gpu);
    }
}

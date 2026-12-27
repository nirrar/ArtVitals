//! Hotspot, temperatura zlacza pamieci i obroty wentylatora GPU NVIDIA przez NVAPI
//! (nvapi64.dll ze sterownika).
//!
//! Tych odczytow nie ma w publicznym NVML. Uzywamy nieudokumentowanych funkcji dokladnie tak jak
//! LibreHardwareMonitor (MPL-2.0; Interop/NvApi.cs, Hardware/Gpu/NvidiaGpu.cs):
//! - `NvAPI_GPU_GetThermalSensors` (0x65FE3AAD): maske sensorow wyznaczamy probujac kolejnych
//!   bitow, temperatury sa w 1/256 C, a indeksy zaleza od generacji karty (`ThermalLayout`),
//! - `NvAPI_GPU_ClientFanCoolersGetStatus` (0x35AED5E8) - obroty wentylatorow (RTX 20 i nowsze),
//!   z rezerwa `NvAPI_GPU_GetTachReading` (0x5F608315) dla starszych kart,
//! - `NvAPI_GPU_ClientVoltRailsGetStatus` (0x465F9BCF) - napiecie rdzenia,
//! - `NvAPI_GPU_PerfPoliciesGetStatus` (0x3D358A0C) - co ogranicza zegar; tej funkcji LHM nie uzywa, uklad struktury
//!   i znaczenie bitow sa z NvAPIWrapper (PrivatePerformanceStatusV1.cs, PerformanceLimit.cs),
//! - `NvAPI_GPU_GetBusId` (0x1BE0B8E5) - dopasowanie uchwytu NVAPI do karty wybranej w NVML.
//!
//! Zaleznosci: crate `windows` (LoadLibraryW/GetProcAddress), `nvml-wrapper` (tylko typ architektury).
//! Nie wymaga uprawnien administratora.

use std::ffi::c_void;

use nvml_wrapper::enums::device::DeviceArchitecture;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, w};

use crate::i18n::tr;
use crate::metrics::GpuLimit;

const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_GET_THERMAL_SENSORS: u32 = 0x65FE_3AAD;
const ID_GET_BUS_ID: u32 = 0x1BE0_B8E5;
const ID_FAN_COOLERS_GET_STATUS: u32 = 0x35AE_D5E8;
const ID_GET_TACH_READING: u32 = 0x5F60_8315;
const ID_VOLT_RAILS_GET_STATUS: u32 = 0x465F_9BCF;
const ID_PERF_POLICIES_GET_STATUS: u32 = 0x3D35_8A0C;
const MAX_PHYSICAL_GPUS: usize = 64;
const MAX_FAN_COOLERS_STATUS_ITEMS: usize = 32;
const NVAPI_OK: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct NvThermalSensors {
    version: u32,
    mask: u32,
    reserved: [i32; 8],
    temperatures: [i32; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NvFanCoolersStatusItem {
    cooler_id: u32,
    current_rpm: u32,
    current_min_level: u32,
    current_max_level: u32,
    current_level: u32,
    reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NvFanCoolersStatus {
    version: u32,
    count: u32,
    reserved: [u64; 4],
    items: [NvFanCoolersStatusItem; MAX_FAN_COOLERS_STATUS_ITEMS],
}

/// `NvGpuClientVoltRailsStatus` z LHM: 0x4C bajtow, napiecie (uV) jako dwie polowki od 0x28.
#[repr(C)]
struct NvVoltRailsStatus {
    version: u32,
    reserved: [u32; 9],
    core_uv_low: u32,
    core_uv_high: u32,
    reserved_end: [u32; 7],
}

#[repr(C)]
struct NvPerfPoliciesStatus {
    version: u32,
    unknown1: u32,
    timer_ns: u64,
    limits: u32,
    unknown2: [u32; 3],
    timers_ns: [u64; 3],
    unknown5: [u32; 326],
}

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *mut c_void;
type InitializeFn = unsafe extern "C" fn() -> i32;
type EnumPhysicalGpusFn = unsafe extern "C" fn(*mut *mut c_void, *mut i32) -> i32;
type GetThermalSensorsFn = unsafe extern "C" fn(*mut c_void, *mut NvThermalSensors) -> i32;
type GetBusIdFn = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FanCoolersGetStatusFn = unsafe extern "C" fn(*mut c_void, *mut NvFanCoolersStatus) -> i32;
type VoltRailsGetStatusFn = unsafe extern "C" fn(*mut c_void, *mut NvVoltRailsStatus) -> i32;
type PerfPoliciesGetStatusFn = unsafe extern "C" fn(*mut c_void, *mut NvPerfPoliciesStatus) -> i32;
type GetTachReadingFn = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;

/// MAKE_NVAPI_VERSION: rozmiar struktury | (wersja << 16).
const fn nvapi_version<T>(version: u32) -> u32 {
    size_of::<T>() as u32 | (version << 16)
}

/// Ktore indeksy `NvAPI_GPU_GetThermalSensors` oznaczaja hotspot i pamiec (jak w LHM NvidiaGpu.cs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalLayout {
    /// Turing (RTX 20), Ampere (RTX 30) i starsze: hotspot = 1, pamiec = 9.
    Default,
    /// Ada (RTX 40): hotspot = 1, pamiec = 7.
    Ada,
    /// Blackwell (RTX 50): brak hotspotu, pamiec = 2.
    Blackwell,
}

impl ThermalLayout {
    fn hotspot_index(self) -> Option<usize> {
        match self {
            Self::Default | Self::Ada => Some(1),
            Self::Blackwell => None,
        }
    }

    fn memory_index(self) -> usize {
        match self {
            Self::Default => 9,
            Self::Ada => 7,
            Self::Blackwell => 2,
        }
    }
}

/// Uklad sensorow dla karty. Najpierw reguly nazw z LHM (prefiks "NVIDIA GeForce RTX 50/40",
/// "Blackwell" w nazwie), potem architektura z NVML - obejmuje karty bez GeForce w nazwie
/// (np. "NVIDIA RTX 4000 Ada Generation"), ktorych LHM nie rozpoznaje. Zwykle `contains("RTX 50")`
/// bylo bledne: pasowalo tez do "RTX 5000 Ada".
pub fn thermal_layout(name: &str, arch: Option<DeviceArchitecture>) -> ThermalLayout {
    let upper = name.to_ascii_uppercase();
    if upper.starts_with("NVIDIA GEFORCE RTX 50") || upper.contains("BLACKWELL") {
        return ThermalLayout::Blackwell;
    }
    if upper.starts_with("NVIDIA GEFORCE RTX 40") {
        return ThermalLayout::Ada;
    }
    match arch {
        Some(DeviceArchitecture::Blackwell) => ThermalLayout::Blackwell,
        Some(DeviceArchitecture::Ada) => ThermalLayout::Ada,
        _ => ThermalLayout::Default,
    }
}

/// Bity z `PerformanceLimit`; przy kilku naraz wygrywa ten, na ktory trzeba zareagowac najpierw.
fn limit_from_bits(bits: u32) -> GpuLimit {
    match bits {
        0 => GpuLimit::None,
        b if b & 0b10 != 0 => GpuLimit::Thermal,
        b if b & 0b1 != 0 => GpuLimit::Power,
        b if b & 0b100 != 0 => GpuLimit::Voltage,
        b if b & 0b1_0000 != 0 => GpuLimit::Headroom,
        _ => GpuLimit::Other,
    }
}

pub struct NvApiGpu {
    _library: HMODULE,
    get_thermal_sensors: Option<GetThermalSensorsFn>,
    fan_coolers_get_status: Option<FanCoolersGetStatusFn>,
    get_tach_reading: Option<GetTachReadingFn>,
    volt_rails_get_status: Option<VoltRailsGetStatusFn>,
    perf_policies_get_status: Option<PerfPoliciesGetStatusFn>,
    gpu: *mut c_void,
    /// 0 = karta nie udostepnia sensorow termicznych NVAPI.
    mask: u32,
    layout: ThermalLayout,
}

// Uchwyt GPU i wskazniki funkcji sa uzywane wylacznie z watku czujnikow.
unsafe impl Send for NvApiGpu {}

impl NvApiGpu {
    /// `bus_id` z NVML (PCI bus) - wybiera ten sam fizyczny GPU, co NVML; bez niego pierwszy uchwyt.
    pub fn new(layout: ThermalLayout, bus_id: Option<u32>) -> Result<Self, String> {
        unsafe {
            let library = LoadLibraryW(w!("nvapi64.dll"))
                .map_err(|err| format!("{} {err}", tr("Brak nvapi64.dll:", "nvapi64.dll not found:")))?;
            let query = GetProcAddress(library, PCSTR(c"nvapi_QueryInterface".as_ptr().cast()))
                .ok_or(tr("Brak nvapi_QueryInterface", "nvapi_QueryInterface not found"))?;
            let query: QueryInterfaceFn = std::mem::transmute(query);
            let resolve = |id: u32| {
                let ptr = query(id);
                (!ptr.is_null()).then_some(ptr)
            };
            let required = |id: u32| {
                let unknown = || format!("{} 0x{id:08X}", tr("NVAPI nie zna funkcji", "NVAPI: unknown function"));
                resolve(id).ok_or_else(unknown)
            };
            let initialize: InitializeFn = std::mem::transmute(required(ID_INITIALIZE)?);
            let enum_gpus: EnumPhysicalGpusFn = std::mem::transmute(required(ID_ENUM_PHYSICAL_GPUS)?);
            // Pozostale funkcje sa opcjonalne - brak jednej nie wylacza pozostalych odczytow.
            let get_thermal_sensors =
                resolve(ID_GET_THERMAL_SENSORS).map(|p| std::mem::transmute::<*mut c_void, GetThermalSensorsFn>(p));
            let get_bus_id = resolve(ID_GET_BUS_ID).map(|p| std::mem::transmute::<*mut c_void, GetBusIdFn>(p));
            let fan_coolers_get_status = resolve(ID_FAN_COOLERS_GET_STATUS)
                .map(|p| std::mem::transmute::<*mut c_void, FanCoolersGetStatusFn>(p));
            let get_tach_reading =
                resolve(ID_GET_TACH_READING).map(|p| std::mem::transmute::<*mut c_void, GetTachReadingFn>(p));
            let volt_rails_get_status = resolve(ID_VOLT_RAILS_GET_STATUS)
                .map(|p| std::mem::transmute::<*mut c_void, VoltRailsGetStatusFn>(p));

            let perf_policies_get_status = resolve(ID_PERF_POLICIES_GET_STATUS)
                .map(|p| std::mem::transmute::<*mut c_void, PerfPoliciesGetStatusFn>(p));

            if initialize() != NVAPI_OK {
                return Err(format!("NvAPI_Initialize {}", tr("nieudane", "failed")));
            }
            let mut handles = [std::ptr::null_mut::<c_void>(); MAX_PHYSICAL_GPUS];
            let mut count = 0i32;
            if enum_gpus(handles.as_mut_ptr(), &mut count) != NVAPI_OK || count < 1 {
                return Err(tr("NVAPI nie widzi karty NVIDIA", "NVAPI sees no NVIDIA card").to_owned());
            }
            let handles = &handles[..(count as usize).min(MAX_PHYSICAL_GPUS)];

            // Indeksy NVAPI i NVML moga wskazywac rozne karty - dopasowanie po numerze szyny PCI (jak LHM).
            let gpu = match (bus_id, get_bus_id) {
                (Some(wanted), Some(get_bus_id)) => handles
                    .iter()
                    .copied()
                    .find(|&handle| {
                        let mut bus = u32::MAX;
                        get_bus_id(handle, &mut bus) == NVAPI_OK && bus == wanted
                    })
                    .unwrap_or(handles[0]),
                _ => handles[0],
            };

            let mut sensor = Self {
                _library: library,
                get_thermal_sensors,
                fan_coolers_get_status,
                get_tach_reading,
                volt_rails_get_status,
                perf_policies_get_status,
                gpu,
                mask: 0,
                layout,
            };
            sensor.mask = sensor.probe_mask();
            log::info!("NVAPI gotowe (maska sensorow 0x{:X}, uklad {:?})", sensor.mask, layout);
            Ok(sensor)
        }
    }

    fn query(&self, mask: u32) -> Option<NvThermalSensors> {
        let get_thermal_sensors = self.get_thermal_sensors?;
        let mut data = NvThermalSensors {
            version: nvapi_version::<NvThermalSensors>(2),
            mask,
            reserved: [0; 8],
            temperatures: [0; 32],
        };
        let status = unsafe { get_thermal_sensors(self.gpu, &mut data) };
        (status == NVAPI_OK).then_some(data)
    }

    /// Najwieksza dzialajaca maska: kolejne bity az do pierwszego bledu (jak w LHM).
    fn probe_mask(&self) -> u32 {
        for bit in 0..32 {
            if self.query(1u32 << bit).is_none() {
                return (1u32 << bit).wrapping_sub(1);
            }
        }
        u32::MAX
    }

    /// (hotspot, temperatura pamieci) w C; 0 oznacza brak sensora (LHM aktywuje tylko != 0).
    pub fn read_thermals(&self) -> (Option<f32>, Option<f32>) {
        if self.mask == 0 {
            return (None, None);
        }
        let Some(data) = self.query(self.mask) else {
            return (None, None);
        };
        let value = |index: usize| {
            let raw = *data.temperatures.get(index)?;
            (raw > 0).then(|| raw as f32 / 256.0)
        };
        (self.layout.hotspot_index().and_then(value), value(self.layout.memory_index()))
    }

    /// Co teraz ogranicza zegar; `None`, gdy sterownik tego nie podaje.
    pub fn read_limit(&self) -> Option<GpuLimit> {
        let get_status = self.perf_policies_get_status?;
        let mut status: NvPerfPoliciesStatus = unsafe { std::mem::zeroed() };
        status.version = nvapi_version::<NvPerfPoliciesStatus>(1);
        (unsafe { get_status(self.gpu, &mut status) } == NVAPI_OK).then(|| limit_from_bits(status.limits))
    }

    /// Napiecie rdzenia (mV); 0 = karta go nie podaje.
    pub fn read_voltage_mv(&self) -> Option<f32> {
        let get_status = self.volt_rails_get_status?;
        let mut status: NvVoltRailsStatus = unsafe { std::mem::zeroed() };
        status.version = nvapi_version::<NvVoltRailsStatus>(1);
        if unsafe { get_status(self.gpu, &mut status) } != NVAPI_OK {
            return None;
        }
        let microvolts = (u64::from(status.core_uv_high) << 32) | u64::from(status.core_uv_low);
        (microvolts > 0).then(|| (microvolts as f64 / 1000.0) as f32)
    }

    /// Obroty pierwszego wentylatora: ClientFanCoolersGetStatus, a gdy niedostepne - GetTachReading
    /// (kolejnosc jak w LHM). 0 RPM jest poprawnym odczytem (tryb pasywny).
    pub fn read_fan_rpm(&self) -> Option<f32> {
        if let Some(get_status) = self.fan_coolers_get_status {
            // Struktura ~1.7 KB - zerowana jak w LHM (tablica Items alokowana pusta).
            let mut status: NvFanCoolersStatus = unsafe { std::mem::zeroed() };
            status.version = nvapi_version::<NvFanCoolersStatus>(1);
            let result = unsafe { get_status(self.gpu, &mut status) };
            if result == NVAPI_OK && status.count > 0 {
                return Some(status.items[0].current_rpm as f32);
            }
        }
        let get_tach = self.get_tach_reading?;
        let mut rpm = 0i32;
        let result = unsafe { get_tach(self.gpu, &mut rpm) };
        (result == NVAPI_OK && rpm >= 0).then_some(rpm as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermal_struct_has_layout_expected_by_nvapi() {
        // 2 x u32 + 8 x i32 + 32 x i32 = 168 bajtow - tak jak w strukturze z LHM.
        assert_eq!(size_of::<NvThermalSensors>(), 168);
        assert_eq!(nvapi_version::<NvThermalSensors>(2), 168 | (2 << 16));
    }

    #[test]
    fn fan_coolers_struct_has_layout_expected_by_nvapi() {
        // Element: 5 x u32 + 8 x u32 = 52 B; calosc: 8 + 4 x u64 + 32 x 52 = 1704 B (Pack=8 w LHM).
        assert_eq!(size_of::<NvFanCoolersStatusItem>(), 52);
        assert_eq!(size_of::<NvFanCoolersStatus>(), 1704);
        assert_eq!(std::mem::offset_of!(NvFanCoolersStatus, items), 40);
    }

    #[test]
    fn volt_rails_struct_has_layout_expected_by_nvapi() {
        assert_eq!(size_of::<NvVoltRailsStatus>(), 0x4C);
        assert_eq!(std::mem::offset_of!(NvVoltRailsStatus, core_uv_low), 0x28);
    }

    #[test]
    fn layout_follows_lhm_name_rules() {
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 4070 Ti", None), ThermalLayout::Ada);
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 4060 Laptop GPU", None), ThermalLayout::Ada);
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 5090", None), ThermalLayout::Blackwell);
        assert_eq!(thermal_layout("NVIDIA RTX PRO 6000 Blackwell Workstation Edition", None), ThermalLayout::Blackwell);
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 3080", None), ThermalLayout::Default);
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 2070 SUPER", None), ThermalLayout::Default);
    }

    #[test]
    fn layout_uses_architecture_when_name_is_not_geforce() {
        // "RTX 5000 Ada" zawiera "RTX 50" - nie moze trafic do ukladu Blackwell.
        let ada = Some(DeviceArchitecture::Ada);
        assert_eq!(thermal_layout("NVIDIA RTX 5000 Ada Generation", ada), ThermalLayout::Ada);
        assert_eq!(thermal_layout("NVIDIA RTX 5000 Ada Generation", None), ThermalLayout::Default);
        assert_eq!(thermal_layout("NVIDIA RTX A4000", Some(DeviceArchitecture::Ampere)), ThermalLayout::Default);
        assert_eq!(thermal_layout("NVIDIA GeForce RTX 3090", Some(DeviceArchitecture::Ampere)), ThermalLayout::Default);
        assert_eq!(thermal_layout("Unknown", Some(DeviceArchitecture::Blackwell)), ThermalLayout::Blackwell);
    }

    #[test]
    fn perf_policies_layout_and_priority() {
        assert_eq!(size_of::<NvPerfPoliciesStatus>(), 0x550);
        assert_eq!(std::mem::offset_of!(NvPerfPoliciesStatus, limits), 16);
        assert_eq!(limit_from_bits(0), GpuLimit::None);
        assert_eq!(limit_from_bits(0b101), GpuLimit::Power);
        assert_eq!(limit_from_bits(0b111), GpuLimit::Thermal);
        assert_eq!(limit_from_bits(0b1_0000), GpuLimit::Headroom);
    }
}

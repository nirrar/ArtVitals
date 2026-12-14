//! Transfer i aktywnosc dyskow z licznikow wydajnosci Windows (PDH).
//!
//! Liczniki `\PhysicalDisk(*)\...` dodawane z symbolem wieloznacznym - jedno zapytanie zwraca
//! wszystkie dyski naraz (`PdhGetFormattedCounterArrayW`), wiec zmiana wybranego dysku nie wymaga
//! nowego zapytania, a nazwy instancji ("0 C:", "1 D: E:", "_Total") nie zaleza od jezyka Windows.
//! Aktywnosc = 100 - `% Idle Time` (jak "Aktywny czas" w Menedzerze zadan; `% Disk Time` przy
//! kolejkach przekracza 100%). Liczniki sa roznicowe: pierwszy odczyt nie ma wartosci.
//! Nie wymaga uprawnien administratora. Zaleznosci: windows (Win32_System_Performance).

use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::{PCWSTR, w};

const ERROR_SUCCESS: u32 = 0;
/// Instancja PDH z suma wszystkich dyskow.
pub const TOTAL_INSTANCE: &str = "_Total";
const BYTES_PER_MB: f64 = 1024.0 * 1024.0;

#[derive(Debug, Default, Clone)]
pub struct DiskReading {
    pub read_mb_s: Option<f32>,
    pub write_mb_s: Option<f32>,
    pub active_pct: Option<f32>,
    /// Dyski fizyczne (nazwy instancji PDH bez `_Total`) - lista wyboru w oknie konfiguracji.
    pub disks: Vec<String>,
}

pub struct DiskSensor {
    query: PDH_HQUERY,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
    idle: PDH_HCOUNTER,
}

// Uchwyty PDH sa uzywane wylacznie z watku czujnikow, do ktorego sensor zostaje przeniesiony.
unsafe impl Send for DiskSensor {}

impl DiskSensor {
    pub fn new() -> Result<Self, String> {
        let mut query = PDH_HQUERY::default();
        unsafe {
            let status = PdhOpenQueryW(None, 0, &mut query);
            if status != ERROR_SUCCESS {
                return Err(format!("PdhOpenQueryW: 0x{status:08X}"));
            }
            let counters = (|| {
                Ok::<_, u32>((
                    add_counter(query, w!("\\PhysicalDisk(*)\\Disk Read Bytes/sec"))?,
                    add_counter(query, w!("\\PhysicalDisk(*)\\Disk Write Bytes/sec"))?,
                    add_counter(query, w!("\\PhysicalDisk(*)\\% Idle Time"))?,
                ))
            })();
            let (read, write, idle) = match counters {
                Ok(counters) => counters,
                Err(status) => {
                    PdhCloseQuery(query);
                    return Err(format!("PdhAddEnglishCounterW (PhysicalDisk): 0x{status:08X}"));
                }
            };
            // Pierwsza probka bazowa - wartosci pojawia sie przy kolejnym odczycie.
            PdhCollectQueryData(query);
            Ok(Self { query, read, write, idle })
        }
    }

    /// Odczyt dla instancji `disk` (pusty napis = suma wszystkich dyskow).
    pub fn read(&mut self, disk: &str) -> DiskReading {
        if unsafe { PdhCollectQueryData(self.query) } != ERROR_SUCCESS {
            return DiskReading::default();
        }
        let instance = if disk.is_empty() { TOTAL_INSTANCE } else { disk };
        let reads = read_array(self.read);
        let pick = |items: &[(String, f64)]| items.iter().find(|(name, _)| name == instance).map(|(_, v)| *v);
        let mut disks: Vec<String> =
            reads.iter().map(|(name, _)| name.clone()).filter(|name| name != TOTAL_INSTANCE).collect();
        disks.sort();
        DiskReading {
            read_mb_s: pick(&reads).map(|v| (v / BYTES_PER_MB) as f32),
            write_mb_s: pick(&read_array(self.write)).map(|v| (v / BYTES_PER_MB) as f32),
            active_pct: pick(&read_array(self.idle)).map(|idle| (100.0 - idle).clamp(0.0, 100.0) as f32),
            disks,
        }
    }
}

unsafe fn add_counter(query: PDH_HQUERY, path: PCWSTR) -> Result<PDH_HCOUNTER, u32> {
    let mut counter = PDH_HCOUNTER::default();
    let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) };
    if status == ERROR_SUCCESS { Ok(counter) } else { Err(status) }
}

/// Wartosci licznika wieloznacznego: (instancja, wartosc). Bledne wartosci sa pomijane.
fn read_array(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut size, mut count) = (0u32, 0u32);
    let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
    if status != PDH_MORE_DATA || size == 0 {
        return Vec::new();
    }
    // Bufor zawiera tablice elementow, a za nia napisy z nazwami - stad rozmiar w bajtach,
    // zaokraglony w gore do calych elementow (wyrownanie).
    let item_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (size as usize).div_ceil(item_size)];
    let status =
        unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buffer.as_mut_ptr())) };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    buffer
        .iter()
        .take(count as usize)
        .filter(|item| item.FmtValue.CStatus == ERROR_SUCCESS)
        .filter_map(|item| {
            let name = unsafe { item.szName.to_string() }.ok()?;
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            value.is_finite().then_some((name, value))
        })
        .collect()
}

impl Drop for DiskSensor {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Odczyt z prawdziwych licznikow - uruchamiany recznie: `cargo test -- --ignored disk`.
    #[test]
    #[ignore]
    fn reads_real_disks() {
        let mut sensor = DiskSensor::new().expect("liczniki PhysicalDisk");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let total = sensor.read("");
        println!("{total:?}");
        assert!(!total.disks.is_empty() && total.read_mb_s.is_some() && total.active_pct.is_some());
        let first = total.disks[0].clone();
        assert!(sensor.read(&first).write_mb_s.is_some());
        assert!(sensor.read("nie ma takiego").read_mb_s.is_none());
    }
}

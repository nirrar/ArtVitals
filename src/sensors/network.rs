//! Transfer sieci (pobieranie / wysylanie) z tablicy interfejsow IP Helper (`GetIfTable2`).
//!
//! Liczone sa tylko fizyczne karty (`HardwareInterface`, bez sterownikow-filtrow), ktore sa
//! polaczone - wirtualne adaptery (Hyper-V, WSL, VPN) przenosza ten sam ruch drugi raz.
//! Predkosc = przyrost licznikow bajtow (`InOctets` / `OutOctets`) od poprzedniego odczytu,
//! wiec pierwszy odczyt nie ma wartosci. Karta wskazywana jest po nazwie (`Alias`, np. "Ethernet").
//! Nie wymaga uprawnien administratora.
//! Zaleznosci: windows (Win32_NetworkManagement_IpHelper, Win32_NetworkManagement_Ndis).

use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

/// Bity `InterfaceAndOperStatusFlags` (kolejnosc pol bitowych w netioapi.h).
const FLAG_HARDWARE_INTERFACE: u8 = 1 << 0;
const FLAG_FILTER_INTERFACE: u8 = 1 << 1;

#[derive(Debug, Default, Clone)]
pub struct NetworkReading {
    pub down_mbit_s: Option<f32>,
    pub up_mbit_s: Option<f32>,
    /// Nazwy polaczonych kart fizycznych - lista wyboru w oknie konfiguracji.
    pub adapters: Vec<String>,
}

/// Liczniki bajtow jednej karty: (nazwa, odebrane, wyslane).
type Counters = (String, u64, u64);

#[derive(Default)]
pub struct NetworkSensor {
    /// Poprzedni odczyt: chwila i liczniki wg LUID karty.
    previous: Option<(Instant, HashMap<u64, Counters>)>,
}

impl NetworkSensor {
    /// Odczyt dla karty `adapter` (pusty napis = suma wszystkich kart fizycznych).
    pub fn read(&mut self, adapter: &str) -> NetworkReading {
        let now = Instant::now();
        let Some(current) = physical_adapters() else {
            self.previous = None;
            return NetworkReading::default();
        };
        let mut adapters: Vec<String> = current.values().map(|(name, _, _)| name.clone()).collect();
        adapters.sort();
        adapters.dedup();
        let rates = self.previous.as_ref().and_then(|(then, previous)| {
            let seconds = now.duration_since(*then).as_secs_f64();
            (seconds > 0.0).then(|| rates(previous, &current, adapter, seconds))
        });
        self.previous = Some((now, current));
        let (down, up) = rates.flatten().unzip();
        NetworkReading { down_mbit_s: down, up_mbit_s: up, adapters }
    }
}

/// Predkosc (pobieranie, wysylanie) w Mb/s z dwoch odczytow. Karty, ktorych nie bylo
/// w poprzednim odczycie, sa pomijane; zresetowany licznik daje 0, a nie ogromny skok.
/// `None`, gdy wybranej karty nie ma (odlaczona albo zmieniona nazwa).
fn rates(previous: &HashMap<u64, Counters>, current: &HashMap<u64, Counters>, adapter: &str, seconds: f64) -> Option<(f32, f32)> {
    let mut found = false;
    let (mut down, mut up) = (0u64, 0u64);
    for (luid, (name, rx, tx)) in current {
        if !adapter.is_empty() && name != adapter {
            continue;
        }
        found = true;
        if let Some((_, prev_rx, prev_tx)) = previous.get(luid) {
            down += rx.saturating_sub(*prev_rx);
            up += tx.saturating_sub(*prev_tx);
        }
    }
    let to_mbit = |bytes: u64| (bytes as f64 * 8.0 / 1_000_000.0 / seconds) as f32;
    found.then(|| (to_mbit(down), to_mbit(up)))
}

/// Polaczone karty fizyczne: LUID -> (nazwa, odebrane bajty, wyslane bajty).
fn physical_adapters() -> Option<HashMap<u64, Counters>> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return None;
    }
    // Tablica ma zmienna dlugosc - `Table` w strukturze to tylko pierwszy element.
    let rows: &[MIB_IF_ROW2] = unsafe {
        let count = (*table).NumEntries as usize;
        std::slice::from_raw_parts(std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(), count)
    };
    let adapters = rows
        .iter()
        .filter(|row| {
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            flags & FLAG_HARDWARE_INTERFACE != 0 && flags & FLAG_FILTER_INTERFACE == 0 && row.OperStatus == IfOperStatusUp
        })
        .map(|row| {
            let luid = unsafe { row.InterfaceLuid.Value };
            (luid, (wide_to_string(&row.Alias), row.InOctets, row.OutOctets))
        })
        .collect();
    unsafe { FreeMibTable(table.cast()) };
    Some(adapters)
}

fn wide_to_string(text: &[u16]) -> String {
    let len = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: &[(u64, &str, u64, u64)]) -> HashMap<u64, Counters> {
        entries.iter().map(|(luid, name, rx, tx)| (*luid, (name.to_string(), *rx, *tx))).collect()
    }

    #[test]
    fn rates_sum_all_adapters_or_pick_one() {
        let before = table(&[(1, "Ethernet", 0, 0), (2, "Wi-Fi", 0, 0)]);
        let after = table(&[(1, "Ethernet", 12_500_000, 1_250_000), (2, "Wi-Fi", 12_500_000, 0)]);
        assert_eq!(rates(&before, &after, "", 1.0), Some((200.0, 10.0)));
        assert_eq!(rates(&before, &after, "Ethernet", 2.0), Some((50.0, 5.0)));
        assert_eq!(rates(&before, &after, "LAN 2", 1.0), None);
    }

    /// Odczyt z prawdziwych kart - uruchamiany recznie: `cargo test -- --ignored network`.
    #[test]
    #[ignore]
    fn reads_real_adapters() {
        let mut sensor = NetworkSensor::default();
        assert!(sensor.read("").down_mbit_s.is_none(), "pierwszy odczyt nie ma predkosci");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let reading = sensor.read("");
        println!("{reading:?}");
        assert!(!reading.adapters.is_empty() && reading.down_mbit_s.is_some());
    }

    #[test]
    fn counter_reset_does_not_spike() {
        let before = table(&[(1, "Ethernet", 1_000_000, 1_000_000)]);
        let after = table(&[(1, "Ethernet", 10, 10), (3, "USB", 999_999, 999_999)]);
        assert_eq!(rates(&before, &after, "", 1.0), Some((0.0, 0.0)));
    }
}

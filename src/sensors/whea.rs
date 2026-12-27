//! Licznik bledow sprzetowych WHEA (Windows Hardware Error Architecture) od startu programu.
//!
//! Zdarzenia dostawcy `Microsoft-Windows-WHEA-Logger` z dziennika "System" (poziomy: krytyczny, blad,
//! ostrzezenie - takze bledy skorygowane). Przy podkrecaniu i undervoltingu CPU oraz RAM to pierwszy znak
//! niestabilnosci, czesto zanim program testujacy zglosi blad.
//! Subskrypcja przyszlych zdarzen zamiast zapytan - nie przeszukuje dziennika przy kazdym odczycie.
//! Nie wymaga uprawnien administratora.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::EventLog::{EVT_HANDLE, EvtClose, EvtNext, EvtSubscribe, EvtSubscribeToFutureEvents};
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{PCWSTR, w};

const WHEA_QUERY: PCWSTR =
    w!("*[System[Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (Level=1 or Level=2 or Level=3)]]");

pub struct WheaMonitor {
    subscription: EVT_HANDLE,
    signal: HANDLE,
    count: u32,
}

// Uchwyty sa uzywane wylacznie z watku czujnikow.
unsafe impl Send for WheaMonitor {}

impl WheaMonitor {
    pub fn new() -> Result<Self, String> {
        Self::subscribe(w!("System"), WHEA_QUERY)
    }

    fn subscribe(channel: PCWSTR, query: PCWSTR) -> Result<Self, String> {
        unsafe {
            // Bez wywolania zwrotnego API wymaga zdarzenia sygnalizujacego, choc sami odpytujemy cyklicznie.
            let signal = CreateEventW(None, true, false, None).map_err(|err| err.to_string())?;
            match EvtSubscribe(None, Some(signal), channel, query, None, None, None, EvtSubscribeToFutureEvents.0) {
                Ok(subscription) => Ok(Self { subscription, signal, count: 0 }),
                Err(err) => {
                    let _ = CloseHandle(signal);
                    Err(err.to_string())
                }
            }
        }
    }

    /// Liczba bledow od startu programu.
    pub fn read(&mut self) -> f32 {
        let mut events = [0isize; 16];
        loop {
            let mut returned = 0u32;
            // Limit 0 ms: brak nowych zdarzen konczy sie bledem ERROR_NO_MORE_ITEMS / timeout.
            if unsafe { EvtNext(self.subscription, &mut events, 0, 0, &mut returned) }.is_err() || returned == 0 {
                return self.count as f32;
            }
            for event in &events[..returned as usize] {
                let _ = unsafe { EvtClose(EVT_HANDLE(*event)) };
            }
            self.count += returned;
        }
    }
}

impl Drop for WheaMonitor {
    fn drop(&mut self) {
        unsafe {
            let _ = EvtClose(self.subscription);
            let _ = CloseHandle(self.signal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_works_without_admin() {
        assert_eq!(WheaMonitor::new().expect("subskrypcja dziennika System").read(), 0.0);
    }

    /// Dopisuje jeden wpis do dziennika "Aplikacja": `cargo test -- --ignored counts_new_events`.
    #[test]
    #[ignore]
    fn counts_new_events() {
        use windows::Win32::System::EventLog::{
            DeregisterEventSource, EVENTLOG_INFORMATION_TYPE, RegisterEventSourceW, ReportEventW,
        };
        let mut monitor =
            WheaMonitor::subscribe(w!("Application"), w!("*[System[Provider[@Name='ArtVitals test']]]")).unwrap();
        assert_eq!(monitor.read(), 0.0);
        unsafe {
            let source = RegisterEventSourceW(None, w!("ArtVitals test")).unwrap();
            let text = [w!("Test licznika zdarzen")];
            ReportEventW(source, EVENTLOG_INFORMATION_TYPE, 0, 1, None, 0, Some(&text), None).unwrap();
            DeregisterEventSource(source).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert_eq!(monitor.read(), 1.0);
        assert_eq!(monitor.read(), 1.0);
    }
}

//! Sprawdzanie, czy jest nowsza wersja programu (tylko po wlaczeniu w ustawieniach albo na zadanie).
//!
//! Pyta GitHuba o adres `releases/latest`, ktory przekierowuje na strone najnowszego wydania - numer wersji
//! jest w naglowku `Location`, wiec niczego nie pobieramy. Zapytanie nie zawiera danych o komputerze.
//! WinHTTP: polaczenie szyfrowane, certyfikat sprawdza Windows, proxy wedlug ustawien systemu.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_LOCATION, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

const RELEASE_URL: &str = "https://github.com/nirrar/ArtVitals/releases/tag/v";
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 3600);
/// Po bledzie (np. brak sieci zaraz po starcie Windows) probujemy szybciej.
const RETRY_INTERVAL: Duration = Duration::from_secs(3600);
const TIMEOUT_MS: i32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }

    /// Strona wydania - adres zlozony z liczb, a nie przepisany z odpowiedzi serwera.
    pub fn url(self) -> String {
        format!("{RELEASE_URL}{self}")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Unknown,
    Checking,
    UpToDate,
    Newer(Version),
    Failed,
}

pub struct Updates {
    state: Arc<Mutex<State>>,
    last_check: Option<Instant>,
}

impl Default for Updates {
    fn default() -> Self {
        Self { state: Arc::new(Mutex::new(State::Unknown)), last_check: None }
    }
}

impl Updates {
    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Czy minal czas od ostatniego sprawdzenia.
    pub fn due(&self) -> bool {
        let interval = if self.state() == State::Failed { RETRY_INTERVAL } else { CHECK_INTERVAL };
        self.last_check.is_none_or(|last| last.elapsed() >= interval)
    }

    /// Sprawdza w tle i wola `done`, gdy jest wynik.
    pub fn check(&mut self, done: impl FnOnce() + Send + 'static) {
        if self.state() == State::Checking {
            return;
        }
        self.last_check = Some(Instant::now());
        let shared = self.state.clone();
        let set = move |state| *shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
        set(State::Checking);
        let finish = set.clone();
        let spawned = std::thread::Builder::new().name("update-check".to_owned()).spawn(move || {
            finish(match latest() {
                Ok(latest) if Version::parse(crate::VERSION).is_some_and(|own| latest > own) => {
                    log::info!("Dostepna nowsza wersja: {latest}");
                    State::Newer(latest)
                }
                Ok(_) => State::UpToDate,
                Err(err) => {
                    log::warn!("Sprawdzanie wersji: {err}");
                    State::Failed
                }
            });
            done();
        });
        if spawned.is_err() {
            set(State::Failed);
        }
    }
}

fn latest() -> Result<Version, String> {
    let location = latest_location().map_err(|err| err.message())?;
    version_from_location(&location).ok_or_else(|| "nieoczekiwana odpowiedz serwera".to_owned())
}

fn version_from_location(location: &str) -> Option<Version> {
    Version::parse(location.strip_prefix(RELEASE_URL)?)
}

/// Uchwyt WinHTTP zamykany razem ze zmienna.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> windows::core::Result<Self> {
        if raw.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Self(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn latest_location() -> windows::core::Result<String> {
    unsafe {
        let session =
            Handle::new(WinHttpOpen(w!("ArtVitals"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        let connection = Handle::new(WinHttpConnect(session.0, w!("github.com"), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("HEAD"),
            w!("/nirrar/ArtVitals/releases/latest"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // Bez podazania za przekierowaniem - interesuje nas tylko jego adres.
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let mut buffer = [0u16; 512];
        let mut bytes = size_of_val(&buffer) as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr().cast()),
            &mut bytes,
            std::ptr::null_mut(),
        )?;
        Ok(String::from_utf16_lossy(&buffer[..(bytes as usize / 2).min(buffer.len())]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let v = |text| Version::parse(text).unwrap();
        assert!(v("0.12.0") > v("0.9.10") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(Version::parse(crate::VERSION).is_some());
    }

    #[test]
    fn only_our_release_page_is_accepted() {
        let good = version_from_location("https://github.com/nirrar/ArtVitals/releases/tag/v0.12.3").unwrap();
        assert_eq!(good.url(), "https://github.com/nirrar/ArtVitals/releases/tag/v0.12.3");
        assert_eq!(version_from_location("https://example.com/nirrar/ArtVitals/releases/tag/v9.0.0"), None);
        assert_eq!(version_from_location("https://github.com/nirrar/ArtVitals/releases/tag/v9.0.0/../x"), None);
        assert_eq!(version_from_location("https://github.com/login"), None);
    }

    #[test]
    #[ignore = "laczy sie z internetem"]
    fn asks_github() {
        println!("najnowsza wersja: {}", latest().unwrap());
    }
}

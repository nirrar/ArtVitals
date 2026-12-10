//! Autostart z Windows jako administrator - zadanie w Harmonogramie zadan.
//!
//! Zadanie `ArtVitals` (folder glowny Harmonogramu) startuje program przy logowaniu biezacego
//! uzytkownika z najwyzszymi uprawnieniami, wiec bez okna UAC przy kazdym starcie (FPS przez ETW,
//! temp. CPU i wentylatory przez PawnIO wymagaja admina). Stan trzymamy tylko w Harmonogramie -
//! nie w `config.toml`, zeby oba sie nie rozjechaly.
//!
//! Zalozenie zadania z najwyzszymi uprawnieniami wymaga admina. Gdy program dziala bez niego,
//! uruchamia sam siebie przez "runas" (jedno okno UAC) z argumentem `--autostart on|off`;
//! ten proces tylko zmienia zadanie i konczy sie (kod wyjscia = HRESULT bledu albo 0),
//! obslugiwany w `main` przed blokada drugiej instancji. Sciezke exe wyznacza zawsze proces,
//! ktory rejestruje zadanie - argumenty nie niosa sciezek.
//!
//! Zaleznosci: crate `windows` (TaskScheduler przez COM, Shell - ShellExecuteExW, Security).
//! Wszystkie operacje sa blokujace - UI wola je w osobnym watku przez `Job`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, HANDLE, VARIANT_FALSE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::TaskScheduler::{
    IExecAction, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, HRESULT, HSTRING, Interface, PCWSTR, w};

use crate::i18n::tr;

/// Nazwa zadania w glownym folderze Harmonogramu zadan.
const TASK_NAME: &str = "ArtVitals";
/// Argument procesu pomocniczego uruchamianego z uprawnieniami administratora.
const CLI_FLAG: &str = "--autostart";
/// Opoznienie startu po zalogowaniu - zasobnik systemowy musi zdazyc wstac (format ISO 8601).
const LOGON_DELAY: &str = "PT10S";

/// Stan zadania autostartu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Brak zadania (albo wylaczone w Harmonogramie).
    Off,
    /// Zadanie uruchamia ten plik exe.
    On,
    /// Zadanie uruchamia inny plik (np. wersja portable przeniesiona w inne miejsce).
    OtherPath(String),
}

/// Operacja w tle: opcjonalna zmiana, potem odczyt stanu. Wynik odbierany przez `poll`.
pub struct Job {
    rx: Receiver<Result<Status, String>>,
}

impl Job {
    /// `change`: `Some(true)` zaklada/aktualizuje zadanie, `Some(false)` je usuwa, `None` tylko odczyt.
    /// `notify` jest wolane po zakonczeniu (np. odswiezenie UI).
    pub fn spawn(change: Option<bool>, notify: impl FnOnce() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = change.map_or(Ok(()), set_enabled).and_then(|()| query());
            if let Err(err) = &result {
                log::warn!("Autostart: {err}");
            }
            let _ = tx.send(result);
            notify();
        });
        Self { rx }
    }

    /// `None` - jeszcze trwa.
    pub fn poll(&self) -> Option<Result<Status, String>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(tr("Przerwano operację", "Operation interrupted").to_owned())),
        }
    }
}

/// Czy proces dziala z uprawnieniami administratora (token podniesiony przez UAC).
/// Nie zmienia sie w trakcie dzialania procesu - odczyt raz.
pub fn is_elevated() -> bool {
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(read_elevation)
}

fn read_elevation() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Obsluga procesu pomocniczego (`--autostart on|off`). `None` - zwykle uruchomienie programu.
/// Zwraca kod wyjscia: 0 albo HRESULT bledu.
pub fn run_from_args() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(CLI_FLAG) {
        return None;
    }
    let enable = match args.next().as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => return Some(HRESULT::from_win32(windows::Win32::Foundation::ERROR_INVALID_PARAMETER.0).0),
    };
    Some(match with_service(|folder| apply(folder, enable)) {
        Ok(()) => 0,
        Err(err) => err.code().0,
    })
}

/// Zaklada albo usuwa zadanie; bez admina przez proces pomocniczy z UAC.
fn set_enabled(enable: bool) -> Result<(), String> {
    if is_elevated() {
        return with_service(|folder| apply(folder, enable)).map_err(|err| describe(&err));
    }
    run_elevated_helper(enable)
}

/// Odczyt stanu zadania - nie wymaga admina.
fn query() -> Result<Status, String> {
    with_service(|folder| {
        let task = match unsafe { folder.GetTask(&BSTR::from(TASK_NAME)) } {
            Ok(task) => task,
            Err(err) if is_not_found(&err) => return Ok(Status::Off),
            Err(err) => return Err(err),
        };
        if unsafe { task.Enabled()? } == VARIANT_FALSE {
            return Ok(Status::Off);
        }
        let actions = unsafe { task.Definition()?.Actions()? };
        // Kolekcje Harmonogramu sa numerowane od 1.
        let action: IExecAction = unsafe { actions.get_Item(1)? }.cast()?;
        let mut command = BSTR::new();
        unsafe { action.Path(&mut command)? };
        let command = command.to_string();
        Ok(if same_exe(&command) { Status::On } else { Status::OtherPath(command) })
    })
    .map_err(|err| describe(&err))
}

fn apply(folder: &ITaskFolder, enable: bool) -> windows::core::Result<()> {
    if !enable {
        return match unsafe { folder.DeleteTask(&BSTR::from(TASK_NAME), 0) } {
            Err(err) if is_not_found(&err) => Ok(()),
            other => other,
        };
    }
    let exe = std::env::current_exe().map_err(|err| windows::core::Error::new(HRESULT::from_win32(err.raw_os_error().unwrap_or(0) as u32), err.to_string()))?;
    let user = current_user().ok_or_else(|| windows::core::Error::new(HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0), "USERNAME"))?;
    let xml = task_xml(&exe, &user);
    let empty = VARIANT::default();
    unsafe {
        folder.RegisterTask(
            &BSTR::from(TASK_NAME),
            &BSTR::from(xml),
            TASK_CREATE_OR_UPDATE.0,
            &empty,
            &empty,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &empty,
        )?;
    }
    log::info!("Autostart: zadanie '{TASK_NAME}' -> {}", exe.display());
    Ok(())
}

/// Polaczenie z lokalnym Harmonogramem i folder glowny. COM inicjowany w biezacym watku
/// (watek roboczy `Job` albo proces pomocniczy) - nie w watku UI.
fn with_service<T>(f: impl FnOnce(&ITaskFolder) -> windows::core::Result<T>) -> windows::core::Result<T> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let empty = VARIANT::default();
            service.Connect(&empty, &empty, &empty, &empty)?;
            let folder = service.GetFolder(&BSTR::from("\\"))?;
            f(&folder)
        })();
        // Obiekty COM sa juz zwolnione (koniec domkniecia) - mozna zamknac COM w tym watku.
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

/// Uruchamia ten sam exe jako administrator z `--autostart on|off` i czeka na wynik.
fn run_elevated_helper(enable: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(format!("{CLI_FLAG} {}", if enable { "on" } else { "off" }));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if let Err(err) = ShellExecuteExW(&mut info) {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return Err(tr("Anulowano - bez zgody administratora nie można zmienić autostartu.", "Cancelled - changing autostart requires administrator approval.").to_owned());
            }
            return Err(describe(&err));
        }
        if info.hProcess.is_invalid() {
            return Err(tr("Nie udało się uruchomić procesu administratora", "Failed to start the administrator process").to_owned());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0u32;
        let exit = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        exit.map_err(|err| describe(&err))?;
        if code != 0 {
            return Err(describe(&windows::core::Error::from_hresult(HRESULT(code as i32))));
        }
    }
    Ok(())
}

/// Definicja zadania. `Priority` 4 = normalny; domyslne 7 obniza tez priorytet I/O i pamieci,
/// co spowalnialoby odczyty czujnikow. Brak limitu czasu i zatrzymywania na baterii.
fn task_xml(exe: &Path, user: &str) -> String {
    let command = xml_escape(&exe.to_string_lossy());
    let dir = xml_escape(&exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    let user = xml_escape(user);
    let description = xml_escape(tr(
        "Uruchamia ArtVitals po zalogowaniu z uprawnieniami administratora (FPS, temperatura CPU, wentylatory).",
        "Starts ArtVitals at logon with administrator rights (FPS, CPU temperature, fans).",
    ));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>ArtVitals</Author>
    <Description>{description}</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
      <Delay>{LOGON_DELAY}</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>"#
    )
}

/// `DOMENA\uzytkownik` - konto, dla ktorego zadanie startuje przy logowaniu.
/// Proces pomocniczy po zgodzie UAC dziala na tym samym koncie i ma te same zmienne.
fn current_user() -> Option<String> {
    let name = std::env::var("USERNAME").ok().filter(|s| !s.is_empty())?;
    Some(match std::env::var("USERDOMAIN").ok().filter(|s| !s.is_empty()) {
        Some(domain) => format!("{domain}\\{name}"),
        None => name,
    })
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Czy zadanie wskazuje biezacy exe (sciezki Windows bez rozrozniania wielkosci liter).
fn same_exe(command: &str) -> bool {
    let command = command.trim().trim_matches('"');
    std::env::current_exe().is_ok_and(|exe| normalize(&exe) == normalize(Path::new(command)))
}

fn normalize(path: &Path) -> String {
    let path: PathBuf = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    path.to_string_lossy().to_lowercase()
}

fn is_not_found(err: &windows::core::Error) -> bool {
    let code = err.code();
    code == ERROR_FILE_NOT_FOUND.to_hresult() || code == ERROR_PATH_NOT_FOUND.to_hresult()
}

fn describe(err: &windows::core::Error) -> String {
    let message = err.message();
    let message = message.trim();
    if message.is_empty() {
        format!("{} 0x{:08X}", tr("Błąd Harmonogramu zadań", "Task Scheduler error"), err.code().0 as u32)
    } else {
        format!("{} {message}", tr("Błąd Harmonogramu zadań:", "Task Scheduler error:"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escapes_special_characters() {
        assert_eq!(xml_escape(r#"C:\A&B\<x>"'.exe"#), r"C:\A&amp;B\&lt;x&gt;&quot;&apos;.exe");
    }

    #[test]
    fn task_xml_contains_command_and_user() {
        let xml = task_xml(Path::new(r"C:\Gry & Apki\ArtVitals.exe"), r"PC\gracz");
        assert!(xml.contains(r"<Command>C:\Gry &amp; Apki\ArtVitals.exe</Command>"));
        assert!(xml.contains(r"<WorkingDirectory>C:\Gry &amp; Apki</WorkingDirectory>"));
        assert!(xml.contains(r"<UserId>PC\gracz</UserId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<Priority>4</Priority>"));
    }
}

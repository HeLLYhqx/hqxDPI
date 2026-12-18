use std::ffi::c_void;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_CALL_NOT_IMPLEMENTED, ERROR_IO_PENDING,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_SERVICE_ALREADY_RUNNING,
    ERROR_SERVICE_DOES_NOT_EXIST, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    NO_ERROR, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::IO::{CancelIo, GetOverlappedResultEx, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent};
use windows_sys::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    CreateServiceW, DeleteService, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
    QueryServiceStatus, RegisterServiceCtrlHandlerExW, SetServiceStatus,
    StartServiceCtrlDispatcherW, StartServiceW, QUERY_SERVICE_CONFIGW, SC_HANDLE,
    SC_MANAGER_CONNECT, SC_MANAGER_CREATE_SERVICE, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP,
    SERVICE_ALL_ACCESS, SERVICE_AUTO_START, SERVICE_CONFIG_DESCRIPTION,
    SERVICE_CONTROL_INTERROGATE, SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP,
    SERVICE_DESCRIPTIONW, SERVICE_ERROR_NORMAL, SERVICE_QUERY_CONFIG,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS,
    SERVICE_STATUS_HANDLE, SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS,
};

use crate::config::{AppConfig, EngineStats, IpcRequest, IpcResponse, LogKind};
use crate::dpi_engine::DpiEngine;

pub const SERVICE_NAME: &str = "hqxDPI";
pub const SERVICE_DISPLAY_NAME: &str = "hqxDPI Arka Plan Hizmeti";
pub const PIPE_NAME: &str = r"\\.\pipe\hqxDPI_Control";

const SERVICE_DESCRIPTION_TEXT: &str = "hqxDPI cerrahi DPI ve şifreli DNS arka plan servisi";
const PIPE_SDDL_ADMIN_SYSTEM: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)";
const PIPE_BUFFER_SIZE: u32 = 65_536;

/// Formats Windows SCM / service Win32 error codes into clear Turkish guidance.
pub fn format_service_win32_error(prefix: &str, err: u32) -> String {
    match err {
        225 | 577 => format!(
            "{prefix} (kod: {err}): Windows Defender Davranış Kalkanı (Behavior:Win32/Execution.A!ml) imzasız servis kaydını engelledi. Windows Güvenliği > Koruma Geçmişi'nden 'Cihazda izin ver' seçin veya klasörü Dışlamalara ekleyin (ya da servis kurmadan doğrudan Uygulama Modunu kullanın)."
        ),
        5 => format!(
            "{prefix} (kod: 5): Erişim reddedildi. Yönetici iznini veya Windows Güvenliği engellemesini kontrol edin."
        ),
        1053 | 1067 => format!(
            "{prefix} (kod: {err}): Servis başlatılırken güvenlik yazılımı tarafından durduruldu veya yanıt vermedi. Windows Güvenliği > Koruma Geçmişi'ni kontrol edin."
        ),
        1072 => format!(
            "{prefix} (kod: 1072): Servis silinmek üzere işaretli. Açık Hizmetler (services.msc) penceresini kapatıp birkaç saniye sonra tekrar deneyin."
        ),
        _ => format!("{prefix} (kod: {err})."),
    }
}

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    NotInstalled,
    Stopped,
    Running,
    Unknown,
}

static SERVICE_STATUS_HANDLE_RAW: AtomicIsize = AtomicIsize::new(0);
static SERVICE_STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

struct ServiceRuntime {
    engine: DpiEngine,
    stats: Arc<EngineStats>,
    running: bool,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16_lossy(slice)
}

fn set_service_status(current_state: u32, exit_code: u32, wait_hint: u32) {
    let raw = SERVICE_STATUS_HANDLE_RAW.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    let controls_accepted = if current_state == SERVICE_RUNNING {
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
    } else {
        0
    };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: current_state,
        dwControlsAccepted: controls_accepted,
        dwWin32ExitCode: exit_code,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: wait_hint,
    };
    unsafe {
        SetServiceStatus(raw as SERVICE_STATUS_HANDLE, &status);
    }
}

unsafe extern "system" fn service_ctrl_handler(
    dw_control: u32,
    _dw_event_type: u32,
    _lp_event_data: *mut c_void,
    _lp_context: *mut c_void,
) -> u32 {
    match dw_control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            set_service_status(SERVICE_STOP_PENDING, NO_ERROR, 5_000);
            SERVICE_STOP_REQUESTED.store(true, Ordering::SeqCst);
            NO_ERROR
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

fn wake_pipe_server() {
    let pipe_w = to_wide_null(PIPE_NAME);
    unsafe {
        let handle = CreateFileW(
            pipe_w.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            CloseHandle(handle);
        }
    }
}

fn handle_ipc_command(runtime: &Arc<Mutex<ServiceRuntime>>, req: IpcRequest) -> IpcResponse {
    let Ok(mut rt) = runtime.lock() else {
        return IpcResponse {
            ok: false,
            engine_running: false,
            message: "Servis çalışma durumu kilitlenemedi.".to_string(),
            stats: Default::default(),
        };
    };

    match req {
        IpcRequest::GetStatus => IpcResponse {
            ok: true,
            engine_running: rt.running,
            message: if rt.running {
                "Koruma aktif".to_string()
            } else {
                "Koruma durduruldu".to_string()
            },
            stats: rt.stats.snapshot(),
        },
        IpcRequest::Start => {
            if rt.running {
                return IpcResponse {
                    ok: true,
                    engine_running: true,
                    message: "Koruma zaten aktif.".to_string(),
                    stats: rt.stats.snapshot(),
                };
            }
            match rt.engine.start() {
                Ok(()) => {
                    rt.running = true;
                    rt.stats
                        .push_log(LogKind::Info, "Arka plan servisi korumayı başlattı.");
                    IpcResponse {
                        ok: true,
                        engine_running: true,
                        message: "Koruma başlatıldı.".to_string(),
                        stats: rt.stats.snapshot(),
                    }
                }
                Err(e) => {
                    rt.running = false;
                    rt.stats
                        .push_log(LogKind::Error, format!("Koruma başlatılamadı: {e}"));
                    IpcResponse {
                        ok: false,
                        engine_running: false,
                        message: e,
                        stats: rt.stats.snapshot(),
                    }
                }
            }
        }
        IpcRequest::Stop => {
            if rt.running {
                rt.engine.stop();
                rt.running = false;
                rt.stats
                    .push_log(LogKind::Info, "Arka plan servisi korumayı durdurdu.");
            }
            IpcResponse {
                ok: true,
                engine_running: false,
                message: "Koruma durduruldu.".to_string(),
                stats: rt.stats.snapshot(),
            }
        }
        IpcRequest::ReloadConfig => {
            let was_running = rt.running;
            if was_running {
                rt.engine.stop();
                rt.running = false;
            }
            let new_cfg = Arc::new(std::sync::RwLock::new(AppConfig::load()));
            rt.engine = DpiEngine::new(new_cfg, Arc::clone(&rt.stats));

            if was_running {
                match rt.engine.start() {
                    Ok(()) => {
                        rt.running = true;
                        rt.stats.push_log(
                            LogKind::Info,
                            "Ayarlar yeniden yüklendi ve koruma sürdürüldü.",
                        );
                        IpcResponse {
                            ok: true,
                            engine_running: true,
                            message: "Ayarlar yeniden yüklendi.".to_string(),
                            stats: rt.stats.snapshot(),
                        }
                    }
                    Err(e) => {
                        rt.running = false;
                        rt.stats.push_log(
                            LogKind::Error,
                            format!("Ayarlar yüklendi ancak motor başlatılamadı: {e}"),
                        );
                        IpcResponse {
                            ok: false,
                            engine_running: false,
                            message: e,
                            stats: rt.stats.snapshot(),
                        }
                    }
                }
            } else {
                rt.stats
                    .push_log(LogKind::Info, "Ayarlar yeniden yüklendi.");
                IpcResponse {
                    ok: true,
                    engine_running: false,
                    message: "Ayarlar yeniden yüklendi.".to_string(),
                    stats: rt.stats.snapshot(),
                }
            }
        }
    }
}

fn serve_pipe_client(pipe: HANDLE, runtime: &Arc<Mutex<ServiceRuntime>>) {
    let mut file = ManuallyDrop::new(unsafe { File::from_raw_handle(pipe as RawHandle) });
    let mut line = String::new();

    {
        let mut reader = BufReader::new(&*file);
        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
            return;
        }
    }

    let response = match serde_json::from_str::<IpcRequest>(line.trim()) {
        Ok(req) => handle_ipc_command(runtime, req),
        Err(e) => IpcResponse {
            ok: false,
            engine_running: false,
            message: format!("Geçersiz IPC isteği: {e}"),
            stats: Default::default(),
        },
    };

    if let Ok(mut json) = serde_json::to_string(&response) {
        json.push('\n');
        let _ = file.write_all(json.as_bytes());
        let _ = file.flush();
        let _ = file.sync_all();
    }
}

fn run_pipe_server(runtime: Arc<Mutex<ServiceRuntime>>) {
    let pipe_w = to_wide_null(PIPE_NAME);
    let sddl_w = to_wide_null(PIPE_SDDL_ADMIN_SYSTEM);

    while !SERVICE_STOP_REQUESTED.load(Ordering::Acquire) {
        let pipe = unsafe {
            let mut p_sd: PSECURITY_DESCRIPTOR = null_mut();
            let has_sd = ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl_w.as_ptr(),
                SDDL_REVISION_1,
                &mut p_sd,
                null_mut(),
            ) != 0
                && !p_sd.is_null();

            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: p_sd,
                bInheritHandle: 0,
            };

            let handle = CreateNamedPipeW(
                pipe_w.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                PIPE_BUFFER_SIZE,
                PIPE_BUFFER_SIZE,
                0,
                if has_sd { &sa } else { null() },
            );

            if has_sd {
                LocalFree(p_sd);
            }
            handle
        };

        if pipe == INVALID_HANDLE_VALUE || pipe.is_null() {
            thread::sleep(Duration::from_millis(200));
            continue;
        }

        let connected = unsafe {
            ConnectNamedPipe(pipe, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED
        };

        if SERVICE_STOP_REQUESTED.load(Ordering::Acquire) {
            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
            break;
        }

        if connected {
            serve_pipe_client(pipe, &runtime);
        }

        unsafe {
            DisconnectNamedPipe(pipe);
            CloseHandle(pipe);
        }
    }
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut *mut u16) {
    SERVICE_STOP_REQUESTED.store(false, Ordering::SeqCst);

    let name_w = to_wide_null(SERVICE_NAME);
    let status_handle =
        RegisterServiceCtrlHandlerExW(name_w.as_ptr(), Some(service_ctrl_handler), null());
    if status_handle.is_null() {
        return;
    }

    SERVICE_STATUS_HANDLE_RAW.store(status_handle as isize, Ordering::Release);
    set_service_status(SERVICE_START_PENDING, NO_ERROR, 5_000);

    let config = Arc::new(std::sync::RwLock::new(AppConfig::load()));
    let stats = Arc::new(EngineStats::default());
    let engine = DpiEngine::new(config, Arc::clone(&stats));

    let runtime = Arc::new(Mutex::new(ServiceRuntime {
        engine,
        stats,
        running: false,
    }));

    let pipe_runtime = Arc::clone(&runtime);
    let pipe_thread = thread::Builder::new()
        .name("hqxDPI-ipc-pipe".to_string())
        .spawn(move || run_pipe_server(pipe_runtime))
        .ok();

    // Report SERVICE_RUNNING immediately so SCM StartServiceW never stalls
    // while WinDivert64.sys initializes.
    set_service_status(SERVICE_RUNNING, NO_ERROR, 0);

    if let Ok(mut rt) = runtime.lock() {
        match rt.engine.start() {
            Ok(()) => {
                rt.running = true;
                rt.stats.push_log(
                    LogKind::Info,
                    "hqxDPI Windows servisi başlatıldı ve koruma aktif.",
                );
            }
            Err(e) => {
                rt.running = false;
                rt.stats.push_log(
                    LogKind::Error,
                    format!("Servis başlangıcında DPI motoru açılamadı: {e}"),
                );
            }
        }
    }

    while !SERVICE_STOP_REQUESTED.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(100));
    }

    set_service_status(SERVICE_STOP_PENDING, NO_ERROR, 5_000);
    wake_pipe_server();

    if let Some(handle) = pipe_thread {
        let _ = handle.join();
    }

    if let Ok(mut rt) = runtime.lock() {
        if rt.running {
            rt.engine.stop();
            rt.running = false;
        }
    }
    let _ = crate::windivert_ffi::unload_windivert_driver();

    set_service_status(SERVICE_STOPPED, NO_ERROR, 0);
    SERVICE_STATUS_HANDLE_RAW.store(0, Ordering::Release);
}

/// Entry point when `hqxDPI.exe --service` is launched by the Windows Service Control Manager.
pub fn run_as_windows_service() -> Result<(), String> {
    let mut name_w = to_wide_null(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name_w.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];

    let ok = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
    if ok != 0 {
        Ok(())
    } else {
        Err(format!(
            "Windows servisi başlatılamadı (StartServiceCtrlDispatcherW kod: {}).",
            unsafe { GetLastError() }
        ))
    }
}

/// Queries the current installation and running state of the `hqxDPI` Windows service.
pub fn query_service_state() -> ServiceState {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return ServiceState::Unknown;
        }

        let name_w = to_wide_null(SERVICE_NAME);
        let svc = OpenServiceW(scm, name_w.as_ptr(), SERVICE_QUERY_STATUS);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            return if err == ERROR_SERVICE_DOES_NOT_EXIST {
                ServiceState::NotInstalled
            } else {
                ServiceState::Unknown
            };
        }

        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let state = if QueryServiceStatus(svc, &mut status) != 0 {
            match status.dwCurrentState {
                SERVICE_RUNNING | SERVICE_START_PENDING => ServiceState::Running,
                SERVICE_STOPPED | SERVICE_STOP_PENDING => ServiceState::Stopped,
                _ => ServiceState::Unknown,
            }
        } else {
            ServiceState::Unknown
        };

        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        state
    }
}

fn parse_service_binary_exe(raw: &str) -> String {
    let trimmed = raw.trim();
    let extracted = if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end_quote) = rest.find('"') {
            &rest[..end_quote]
        } else {
            rest
        }
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(" --service") {
        trimmed[..idx].trim()
    } else {
        trimmed
    };

    extracted
        .strip_prefix(r"\\?\")
        .unwrap_or(extracted)
        .trim()
        .to_string()
}

/// Inspects the installed service's binary path and returns `Some(old_path)` if it differs
/// from the currently running `hqxDPI.exe` (for example, when the portable folder was moved).
pub fn is_service_path_outdated() -> Option<String> {
    let current_exe = std::env::current_exe().ok()?;
    let current_str = current_exe.to_string_lossy();
    let current_norm = current_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&current_str)
        .trim();

    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return None;
        }

        let name_w = to_wide_null(SERVICE_NAME);
        let svc = OpenServiceW(scm, name_w.as_ptr(), SERVICE_QUERY_CONFIG);
        if svc.is_null() {
            CloseServiceHandle(scm);
            return None;
        }

        let mut bytes_needed: u32 = 0;
        QueryServiceConfigW(svc, null_mut(), 0, &mut bytes_needed);
        if bytes_needed == 0 {
            CloseServiceHandle(svc);
            CloseServiceHandle(scm);
            return None;
        }

        let word_count = (bytes_needed as usize).div_ceil(std::mem::size_of::<u64>());
        let mut aligned_buf = vec![0u64; word_count];
        let cfg_ptr = aligned_buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW;

        let result = if QueryServiceConfigW(svc, cfg_ptr, bytes_needed, &mut bytes_needed) != 0 {
            let raw_bin = wide_ptr_to_string((*cfg_ptr).lpBinaryPathName);
            let installed_exe = parse_service_binary_exe(&raw_bin);
            if !installed_exe.is_empty() && !installed_exe.eq_ignore_ascii_case(current_norm) {
                Some(installed_exe)
            } else {
                None
            }
        } else {
            None
        };

        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        result
    }
}

/// Installs (or updates the path of) the `hqxDPI` Windows service and starts it.
pub fn install_and_start_service() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Uygulama yolu alınamadı: {e}"))?;
    let bin_path = format!("\"{}\" --service", exe.display());

    let name_w = to_wide_null(SERVICE_NAME);
    let display_w = to_wide_null(SERVICE_DISPLAY_NAME);
    let bin_w = to_wide_null(&bin_path);
    let mut desc_w = to_wide_null(SERVICE_DESCRIPTION_TEXT);

    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE);
        if scm.is_null() {
            return Err(format!(
                "Hizmet Yöneticisi (SCM) açılamadı. Yönetici izni gerekli (kod: {}).",
                GetLastError()
            ));
        }

        let existing = OpenServiceW(scm, name_w.as_ptr(), SERVICE_ALL_ACCESS);
        let svc: SC_HANDLE = if !existing.is_null() {
            let ok = ChangeServiceConfigW(
                existing,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                bin_w.as_ptr(),
                null(),
                null_mut(),
                null(),
                null(),
                null(),
                display_w.as_ptr(),
            );
            if ok == 0 {
                let err = GetLastError();
                CloseServiceHandle(existing);
                CloseServiceHandle(scm);
                return Err(format_service_win32_error("Mevcut servis güncellenemedi", err));
            }
            existing
        } else {
            let created = CreateServiceW(
                scm,
                name_w.as_ptr(),
                display_w.as_ptr(),
                SERVICE_ALL_ACCESS,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                bin_w.as_ptr(),
                null(),
                null_mut(),
                null(),
                null(),
                null(),
            );
            if created.is_null() {
                let err = GetLastError();
                CloseServiceHandle(scm);
                return Err(format_service_win32_error("Windows servisi oluşturulamadı", err));
            }
            created
        };

        let desc = SERVICE_DESCRIPTIONW {
            lpDescription: desc_w.as_mut_ptr(),
        };
        ChangeServiceConfig2W(
            svc,
            SERVICE_CONFIG_DESCRIPTION,
            &desc as *const SERVICE_DESCRIPTIONW as *const c_void,
        );

        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let already_running =
            QueryServiceStatus(svc, &mut status) != 0 && status.dwCurrentState == SERVICE_RUNNING;

        if !already_running {
            let started = StartServiceW(svc, 0, null());
            if started == 0 {
                let err = GetLastError();
                if err != ERROR_SERVICE_ALREADY_RUNNING {
                    CloseServiceHandle(svc);
                    CloseServiceHandle(scm);
                    return Err(format_service_win32_error("Servis başlatılamadı", err));
                }
            }

            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if QueryServiceStatus(svc, &mut status) != 0
                    && status.dwCurrentState == SERVICE_RUNNING
                {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
        }

        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
    }

    Ok("hqxDPI arka plan servisi kuruldu ve başlatıldı.".to_string())
}

/// Stops the `hqxDPI` Windows service (waiting up to 5s), removes it from SCM,
/// and unloads the WinDivert kernel driver so no background driver remains.
pub fn stop_and_remove_service() -> Result<String, String> {
    let name_w = to_wide_null(SERVICE_NAME);

    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(format!(
                "Hizmet Yöneticisi (SCM) açılamadı (kod: {}).",
                GetLastError()
            ));
        }

        let svc = OpenServiceW(scm, name_w.as_ptr(), SERVICE_ALL_ACCESS);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            let _ = crate::windivert_ffi::unload_windivert_driver();
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok("Servis zaten kurulu değil; sürücü temizlendi.".to_string());
            }
            return Err(format!("Servis açılamadı (kod: {err})."));
        }

        let mut status: SERVICE_STATUS = std::mem::zeroed();
        if QueryServiceStatus(svc, &mut status) != 0 && status.dwCurrentState != SERVICE_STOPPED {
            ControlService(svc, SERVICE_CONTROL_STOP, &mut status);
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if QueryServiceStatus(svc, &mut status) != 0
                    && status.dwCurrentState == SERVICE_STOPPED
                {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
        }

        let deleted = DeleteService(svc);
        let del_err = GetLastError();
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);

        let _ = crate::windivert_ffi::unload_windivert_driver();

        if deleted == 0 {
            return Err(format!("Servis silinemedi (kod: {del_err})."));
        }
    }

    Ok("hqxDPI arka plan servisi durduruldu ve kaldırıldı.".to_string())
}

fn send_ipc_request_to_pipe(
    pipe_name: &str,
    req: &IpcRequest,
    timeout_ms: u32,
) -> Result<IpcResponse, String> {
    let pipe_w = to_wide_null(pipe_name);
    let mut raw_handle: HANDLE = INVALID_HANDLE_VALUE;

    for attempt in 0..2 {
        raw_handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };

        if raw_handle != INVALID_HANDLE_VALUE && !raw_handle.is_null() {
            break;
        }

        let err = unsafe { GetLastError() };
        if err == ERROR_PIPE_BUSY && attempt == 0 {
            unsafe {
                WaitNamedPipeW(pipe_w.as_ptr(), 400);
            }
            continue;
        }

        return Err(format!("Servis iletişim kanalına bağlanılamadı (kod: {err})."));
    }

    if raw_handle == INVALID_HANDLE_VALUE || raw_handle.is_null() {
        return Err("Servis iletişim kanalı açılamadı.".to_string());
    }

    let handle_guard = HandleGuard(raw_handle);
    let handle = handle_guard.0;

    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    if ev.is_null() {
        return Err("IPC bekleme olayı oluşturulamadı.".to_string());
    }
    let _ev_guard = HandleGuard(ev);

    let mut payload = serde_json::to_string(req)
        .map_err(|e| format!("IPC isteği serileştirilemedi: {e}"))?;
    payload.push('\n');
    let bytes = payload.as_bytes();

    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);

    // 1. Overlapped write with bounded timeout
    let mut written_total = 0usize;
    while written_total < bytes.len() {
        let remaining_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u32::MAX as u128) as u32;
        if remaining_ms == 0 {
            return Err(
                "Servis iletişim zaman aşımı (Windows Güvenliği servisi bekletiyor olabilir)."
                    .to_string(),
            );
        }

        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = ev;
        unsafe {
            ResetEvent(ev);
        }

        let chunk = &bytes[written_total..];
        let mut transferred: u32 = 0;
        let ok = unsafe {
            WriteFile(
                handle,
                chunk.as_ptr(),
                chunk.len() as u32,
                &mut transferred,
                &mut ov,
            )
        };

        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_IO_PENDING {
                return Err(format!("IPC isteği gönderilemedi (kod: {err})."));
            }
            let wait_ok = unsafe {
                GetOverlappedResultEx(handle, &ov, &mut transferred, remaining_ms, 0)
            };
            if wait_ok == 0 {
                let wait_err = unsafe { GetLastError() };
                unsafe {
                    CancelIo(handle);
                }
                if wait_err == WAIT_TIMEOUT {
                    return Err(
                        "Servis iletişim zaman aşımı (Windows Güvenliği servisi bekletiyor olabilir)."
                            .to_string(),
                    );
                }
                return Err(format!("IPC yazma hatası (kod: {wait_err})."));
            }
        }

        if transferred == 0 {
            return Err("IPC yazma işlemi tamamlanamadı.".to_string());
        }
        written_total += transferred as usize;
    }

    // 2. Overlapped read until newline with bounded timeout
    let mut response_bytes = Vec::with_capacity(1024);
    let mut buf = [0u8; 4096];
    while response_bytes.len() < PIPE_BUFFER_SIZE as usize {
        let remaining_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u32::MAX as u128) as u32;
        if remaining_ms == 0 {
            return Err(
                "Servis iletişim zaman aşımı (Windows Güvenliği servisi bekletiyor olabilir)."
                    .to_string(),
            );
        }

        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = ev;
        unsafe {
            ResetEvent(ev);
        }

        let mut read_len: u32 = 0;
        let ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read_len,
                &mut ov,
            )
        };

        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_IO_PENDING {
                if !response_bytes.is_empty() {
                    break;
                }
                return Err(format!("IPC yanıtı okunamadı (kod: {err})."));
            }
            let wait_ok = unsafe {
                GetOverlappedResultEx(handle, &ov, &mut read_len, remaining_ms, 0)
            };
            if wait_ok == 0 {
                let wait_err = unsafe { GetLastError() };
                unsafe {
                    CancelIo(handle);
                }
                if wait_err == WAIT_TIMEOUT {
                    return Err(
                        "Servis iletişim zaman aşımı (Windows Güvenliği servisi bekletiyor olabilir)."
                            .to_string(),
                    );
                }
                if !response_bytes.is_empty() {
                    break;
                }
                return Err(format!("IPC okuma hatası (kod: {wait_err})."));
            }
        }

        if read_len == 0 {
            break;
        }
        response_bytes.extend_from_slice(&buf[..read_len as usize]);
        if response_bytes.contains(&b'\n') {
            break;
        }
    }

    let response_line = String::from_utf8_lossy(&response_bytes);
    let first_line = response_line.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        return Err("Servis boş IPC yanıtı döndürdü.".to_string());
    }

    serde_json::from_str::<IpcResponse>(first_line)
        .map_err(|e| format!("IPC yanıtı ayrıştırılamadı: {e}"))
}

/// Sends a JSON `IpcRequest` line to `\\.\pipe\hqxDPI_Control` with a bounded timeout (ms).
pub fn send_ipc_request_timeout(req: &IpcRequest, timeout_ms: u32) -> Result<IpcResponse, String> {
    send_ipc_request_to_pipe(PIPE_NAME, req, timeout_ms)
}

/// Sends a JSON `IpcRequest` line to `\\.\pipe\hqxDPI_Control` and returns the parsed `IpcResponse`.
pub fn send_ipc_request(req: &IpcRequest) -> Result<IpcResponse, String> {
    send_ipc_request_timeout(req, 2_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_and_unquoted_service_paths() {
        assert_eq!(
            parse_service_binary_exe(r#""C:\Program Files\hqxDPI\hqxDPI.exe" --service"#),
            r"C:\Program Files\hqxDPI\hqxDPI.exe"
        );
        assert_eq!(
            parse_service_binary_exe(r"D:\hqxDPI\hqxDPI.exe --service"),
            r"D:\hqxDPI\hqxDPI.exe"
        );
        assert_eq!(
            parse_service_binary_exe(r#""\\?\D:\hqxDPI\hqxDPI.exe" --service"#),
            r"D:\hqxDPI\hqxDPI.exe"
        );
    }

    #[test]
    fn formats_defender_and_scm_error_codes() {
        let msg_225 = format_service_win32_error("Servis başlatılamadı", 225);
        assert!(msg_225.contains("Behavior:Win32/Execution.A!ml"));
        assert!(msg_225.contains("225"));

        let msg_1072 = format_service_win32_error("Windows servisi oluşturulamadı", 1072);
        assert!(msg_1072.contains("1072"));
        assert!(msg_1072.contains("services.msc"));
    }

    #[test]
    fn sddl_admin_system_descriptor_is_valid() {
        let sddl_w = to_wide_null(PIPE_SDDL_ADMIN_SYSTEM);
        let mut p_sd: PSECURITY_DESCRIPTOR = null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl_w.as_ptr(),
                SDDL_REVISION_1,
                &mut p_sd,
                null_mut(),
            )
        };
        assert_ne!(ok, 0);
        assert!(!p_sd.is_null());
        unsafe {
            LocalFree(p_sd);
        }
    }

    #[test]
    fn overlapped_ipc_roundtrip_and_timeout_work() {
        let pid = std::process::id();
        let pipe_name = format!(r"\\.\pipe\hqxDPI_Test_{pid}");
        let pipe_w = to_wide_null(&pipe_name);

        // 1. Round-trip test
        let pipe_w_rt = pipe_w.clone();
        let server_rt = thread::spawn(move || unsafe {
            let h = CreateNamedPipeW(
                pipe_w_rt.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                null(),
            );
            assert_ne!(h, INVALID_HANDLE_VALUE);
            let _ = ConnectNamedPipe(h, null_mut());
            let mut f = ManuallyDrop::new(File::from_raw_handle(h as RawHandle));
            let mut line = String::new();
            let _ = BufReader::new(&*f).read_line(&mut line);
            let resp = IpcResponse {
                ok: true,
                engine_running: true,
                message: "ok-test".to_string(),
                stats: Default::default(),
            };
            let mut out = serde_json::to_string(&resp).unwrap();
            out.push('\n');
            let _ = f.write_all(out.as_bytes());
            let _ = f.flush();
            let _ = f.sync_all();
            DisconnectNamedPipe(h);
            CloseHandle(h);
        });

        thread::sleep(Duration::from_millis(60));
        let resp = send_ipc_request_to_pipe(&pipe_name, &IpcRequest::GetStatus, 1_500)
            .expect("round-trip IPC should succeed");
        assert!(resp.ok);
        assert!(resp.engine_running);
        assert_eq!(resp.message, "ok-test");
        let _ = server_rt.join();

        // 2. Timeout test: server accepts connection but never writes a reply
        let pipe_name_to = format!(r"\\.\pipe\hqxDPI_Test_Timeout_{pid}");
        let pipe_w_to = to_wide_null(&pipe_name_to);
        let server_to = thread::spawn(move || unsafe {
            let h = CreateNamedPipeW(
                pipe_w_to.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                null(),
            );
            assert_ne!(h, INVALID_HANDLE_VALUE);
            let _ = ConnectNamedPipe(h, null_mut());
            thread::sleep(Duration::from_millis(700));
            DisconnectNamedPipe(h);
            CloseHandle(h);
        });

        thread::sleep(Duration::from_millis(60));
        let start = Instant::now();
        let err = send_ipc_request_to_pipe(&pipe_name_to, &IpcRequest::GetStatus, 250)
            .expect_err("silent server must time out cleanly");
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "timeout took too long: {:?}",
            start.elapsed()
        );
        assert!(err.contains("zaman aşımı"));
        let _ = server_to.join();
    }
}

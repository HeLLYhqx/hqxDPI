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
    CloseHandle, GetLastError, ERROR_CALL_NOT_IMPLEMENTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, GENERIC_READ, GENERIC_WRITE,
    HANDLE, INVALID_HANDLE_VALUE, NO_ERROR,
};
use windows_sys::Win32::Security::{
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl, SECURITY_ATTRIBUTES,
    SECURITY_DESCRIPTOR,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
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
const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
const PIPE_BUFFER_SIZE: u32 = 65_536;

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
    }
}

fn run_pipe_server(runtime: Arc<Mutex<ServiceRuntime>>) {
    let pipe_w = to_wide_null(PIPE_NAME);

    while !SERVICE_STOP_REQUESTED.load(Ordering::Acquire) {
        let pipe = unsafe {
            let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
            let sd_ptr = &mut sd as *mut SECURITY_DESCRIPTOR as *mut c_void;
            let sa_ptr = if InitializeSecurityDescriptor(sd_ptr, SECURITY_DESCRIPTOR_REVISION) != 0
                && SetSecurityDescriptorDacl(sd_ptr, 1, null(), 0) != 0
            {
                Some(SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd_ptr,
                    bInheritHandle: 0,
                })
            } else {
                None
            };

            CreateNamedPipeW(
                pipe_w.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                PIPE_BUFFER_SIZE,
                PIPE_BUFFER_SIZE,
                0,
                sa_ptr
                    .as_ref()
                    .map(|sa| sa as *const SECURITY_ATTRIBUTES)
                    .unwrap_or(null()),
            )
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
    let mut engine = DpiEngine::new(config, Arc::clone(&stats));
    let running = match engine.start() {
        Ok(()) => {
            stats.push_log(
                LogKind::Info,
                "hqxDPI Windows servisi başlatıldı ve koruma aktif.",
            );
            true
        }
        Err(e) => {
            stats.push_log(
                LogKind::Error,
                format!("Servis başlangıcında DPI motoru açılamadı: {e}"),
            );
            false
        }
    };

    let runtime = Arc::new(Mutex::new(ServiceRuntime {
        engine,
        stats,
        running,
    }));

    let pipe_runtime = Arc::clone(&runtime);
    let pipe_thread = thread::Builder::new()
        .name("hqxDPI-ipc-pipe".to_string())
        .spawn(move || run_pipe_server(pipe_runtime))
        .ok();

    set_service_status(SERVICE_RUNNING, NO_ERROR, 0);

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
                return Err(format!("Mevcut servis güncellenemedi (kod: {err})."));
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
                return Err(format!("Windows servisi oluşturulamadı (kod: {err})."));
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
                    return Err(format!("Servis başlatılamadı (kod: {err})."));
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

/// Sends a JSON `IpcRequest` line to `\\.\pipe\hqxDPI_Control` and returns the parsed `IpcResponse`.
pub fn send_ipc_request(req: &IpcRequest) -> Result<IpcResponse, String> {
    let pipe_w = to_wide_null(PIPE_NAME);
    let mut handle: HANDLE = INVALID_HANDLE_VALUE;

    for attempt in 0..4 {
        handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };

        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            break;
        }

        let err = unsafe { GetLastError() };
        if err == ERROR_PIPE_BUSY && attempt < 3 {
            unsafe {
                WaitNamedPipeW(pipe_w.as_ptr(), 1_500);
            }
            continue;
        }

        return Err(format!("Servis iletişim kanalına bağlanılamadı (kod: {err})."));
    }

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err("Servis iletişim kanalı açılamadı.".to_string());
    }

    let mut file = unsafe { File::from_raw_handle(handle as RawHandle) };
    let mut payload = serde_json::to_string(req)
        .map_err(|e| format!("IPC isteği serileştirilemedi: {e}"))?;
    payload.push('\n');

    file.write_all(payload.as_bytes())
        .map_err(|e| format!("IPC isteği gönderilemedi: {e}"))?;
    file.flush()
        .map_err(|e| format!("IPC isteği iletilemedi: {e}"))?;

    let mut reader = BufReader::new(&file);
    let mut response_line = String::new();
    reader
        .read_line(&mut response_line)
        .map_err(|e| format!("IPC yanıtı okunamadı: {e}"))?;

    if response_line.trim().is_empty() {
        return Err("Servis boş IPC yanıtı döndürdü.".to_string());
    }

    serde_json::from_str::<IpcResponse>(response_line.trim())
        .map_err(|e| format!("IPC yanıtı ayrıştırılamadı: {e}"))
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
}

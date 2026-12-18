use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, GetCurrentProcessId, OpenEventW,
    OpenProcessToken, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow,
    GWL_EXSTYLE, LWA_ALPHA, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWMINNOACTIVE,
};

/// Windows Task Scheduler task name for automatic logon startup.
pub const STARTUP_TASK_NAME: &str = "hqxDPI_AutoStart";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SYNCHRONIZE_ACCESS: u32 = 0x0010_0000;
const SINGLE_INSTANCE_MUTEX_GLOBAL: &str = "Global\\hqxDPI_SingleInstance_GUI";
const SINGLE_INSTANCE_MUTEX_LOCAL: &str = "Local\\hqxDPI_SingleInstance_GUI";
const WAKE_EVENT_NAME: &str = "Local\\hqxDPI_ShowWindow";

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Checks whether the `hqxDPI_AutoStart` scheduled task currently exists.
pub fn is_startup_enabled() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", STARTUP_TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Enables or disables automatic startup at Windows logon via Task Scheduler
/// (highest privileges, minimized to system tray).
pub fn set_startup_enabled(enable: bool) -> Result<(), String> {
    if enable {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Uygulama yolu alınamadı: {e}"))?;
        let task_run = format!("\"{}\" --minimized", exe.display());

        let out = Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                STARTUP_TASK_NAME,
                "/TR",
                &task_run,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("schtasks.exe çalıştırılamadı: {e}"))?;

        if out.status.success() {
            Ok(())
        } else {
            let err_msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let out_msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err_msg.is_empty() { err_msg } else { out_msg };
            Err(format!("Başlangıç görevi oluşturulamadı: {detail}"))
        }
    } else {
        let out = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", STARTUP_TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("schtasks.exe çalıştırılamadı: {e}"))?;

        if out.status.success() || !is_startup_enabled() {
            Ok(())
        } else {
            let err_msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("Başlangıç görevi silinemedi: {err_msg}"))
        }
    }
}

/// Returns `true` if the current process is running with elevated (Administrator) privileges.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut return_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_len,
        );
        CloseHandle(token);

        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Ensures only a single GUI instance runs at a time, waking the existing window if relaunched.
pub struct SingleInstanceGuard {
    mutex: HANDLE,
    wake_event: HANDLE,
}

unsafe impl Send for SingleInstanceGuard {}

impl SingleInstanceGuard {
    /// Attempts to acquire the single-instance mutex.
    /// If another GUI instance is already running, signals its wake event and returns `None`.
    pub fn try_acquire_or_wake_existing() -> Option<Self> {
        unsafe {
            let global_name = to_wide_null(SINGLE_INSTANCE_MUTEX_GLOBAL);
            let mut mutex = CreateMutexW(null(), 1, global_name.as_ptr());
            let mut last_err = GetLastError();

            if mutex.is_null() {
                let local_name = to_wide_null(SINGLE_INSTANCE_MUTEX_LOCAL);
                mutex = CreateMutexW(null(), 1, local_name.as_ptr());
                last_err = GetLastError();
            }

            if mutex.is_null() {
                return None;
            }

            if last_err == ERROR_ALREADY_EXISTS {
                CloseHandle(mutex);
                let event_name = to_wide_null(WAKE_EVENT_NAME);
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                if !ev.is_null() {
                    SetEvent(ev);
                    CloseHandle(ev);
                }
                return None;
            }

            let event_name = to_wide_null(WAKE_EVENT_NAME);
            let wake_event = CreateEventW(null(), 0, 0, event_name.as_ptr());

            Some(Self { mutex, wake_event })
        }
    }

    /// Non-blocking check for whether a second instance requested the main window to be shown.
    pub fn poll_wake_signal(&self) -> bool {
        if self.wake_event.is_null() {
            return false;
        }
        unsafe { WaitForSingleObject(self.wake_event, 0) == WAIT_OBJECT_0 }
    }

    /// Spawns a zero-CPU kernel-wait thread (`WaitForSingleObject`) that immediately restores
    /// the main window and wakes `egui` if a second `hqxDPI.exe` instance is launched.
    pub fn spawn_wake_listener(
        &self,
        main_hwnd: Arc<AtomicIsize>,
        hidden_flag: Arc<AtomicBool>,
        wake_cond: Arc<(Mutex<u64>, Condvar)>,
        egui_ctx: eframe::egui::Context,
    ) {
        std::thread::Builder::new()
            .name("hqxDPI-wake-watcher".to_string())
            .spawn(move || unsafe {
                let event_name = to_wide_null(WAKE_EVENT_NAME);
                let ev = OpenEventW(SYNCHRONIZE_ACCESS, 0, event_name.as_ptr());
                if ev.is_null() {
                    return;
                }
                loop {
                    let res = WaitForSingleObject(ev, 0xFFFF_FFFF);
                    if res == WAIT_OBJECT_0 {
                        hidden_flag.store(false, Ordering::SeqCst);
                        let raw = main_hwnd.load(Ordering::Acquire);
                        if raw != 0 {
                            restore_hwnd_win32(raw);
                        }
                        if let Ok(mut seq) = wake_cond.0.lock() {
                            *seq = seq.wrapping_add(1);
                            wake_cond.1.notify_all();
                        }
                        egui_ctx.request_repaint();
                    } else {
                        break;
                    }
                }
                CloseHandle(ev);
            })
            .ok();
    }
}

/// Finds the top-level Win32 HWND of our main `hqxDPI` window (excluding the hidden tray window).
pub fn find_main_app_hwnd() -> isize {
    struct SearchCtx {
        pid: u32,
        found: isize,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = &mut *(lparam as *mut SearchCtx);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid != ctx.pid {
            return 1;
        }

        let mut class_buf = [0u16; 128];
        let clen = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if clen > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..clen as usize]);
            if class_name == "hqxDPI_TrayWndClass" {
                return 1;
            }
        }

        let mut title_buf = [0u16; 128];
        let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if tlen > 0 {
            let title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
            if title.contains("hqxDPI") {
                ctx.found = hwnd as isize;
                return 0;
            }
        }
        1
    }

    let mut ctx = SearchCtx {
        pid: unsafe { GetCurrentProcessId() },
        found: 0,
    };
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut SearchCtx as LPARAM);
    }
    ctx.found
}

/// Restores a minimized or tray-hidden Win32 window (re-enabling taskbar button & opacity)
/// and brings it to the foreground.
pub fn restore_hwnd_win32(raw_hwnd: isize) {
    if raw_hwnd == 0 {
        return;
    }
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_LAYERED: isize = 0x0008_0000;

    unsafe {
        let hwnd = raw_hwnd as HWND;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex & (WS_EX_TOOLWINDOW | WS_EX_LAYERED)) != 0 {
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                (ex & !(WS_EX_TOOLWINDOW | WS_EX_LAYERED)) | WS_EX_APPWINDOW,
            );
        }
        ShowWindow(hwnd, SW_SHOW);
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

/// Hides a Win32 window to the System Tray (invisible on screen, Taskbar, and Alt+Tab)
/// while keeping `WS_VISIBLE` + `WS_MINIMIZE` (`SW_SHOWMINNOACTIVE`) so `eframe`/`winit`
/// sleeps cleanly at 0.00% CPU instead of spinning on `!IsWindowVisible`.
pub fn hide_hwnd_win32(raw_hwnd: isize) {
    if raw_hwnd == 0 {
        return;
    }
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_LAYERED: isize = 0x0008_0000;

    unsafe {
        let hwnd = raw_hwnd as HWND;
        // Brief SW_HIDE pulse tells Windows Explorer to remove the taskbar button immediately
        ShowWindow(hwnd, SW_HIDE);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        );
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
    }
}

/// Returns `true` if the Win32 window is currently minimized to the taskbar (`IsIconic`).
pub fn is_hwnd_iconic(raw_hwnd: isize) -> bool {
    raw_hwnd != 0 && unsafe { IsIconic(raw_hwnd as HWND) != 0 }
}

/// Applies seamless Windows 11 native Dark/Light titlebar & matching caption color via `dwmapi.dll`.
pub fn apply_win11_titlebar_theme(raw_hwnd: isize, dark: bool) {
    if raw_hwnd == 0 {
        return;
    }
    type FnDwmSetWindowAttribute =
        unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32;

    unsafe {
        let dll_name = to_wide_null("dwmapi.dll");
        let hmod = LoadLibraryW(dll_name.as_ptr());
        if hmod.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(hmod, b"DwmSetWindowAttribute\0".as_ptr()) {
            let dwm_set: FnDwmSetWindowAttribute = std::mem::transmute_copy(&proc);
            let hwnd = raw_hwnd as HWND;

            // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
            let use_dark: u32 = if dark { 1 } else { 0 };
            let _ = dwm_set(
                hwnd,
                20,
                &use_dark as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // DWMWA_CAPTION_COLOR = 35 (COLORREF is 0x00BBGGRR)
            // Dark: #0C121E -> 0x001E120C, Light: #FFFFFF -> 0x00FFFFFF
            let caption_color: u32 = if dark { 0x001E_120C } else { 0x00FF_FFFF };
            let _ = dwm_set(
                hwnd,
                35,
                &caption_color as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // DWMWA_BORDER_COLOR = 34
            let border_color: u32 = if dark { 0x003D_271B } else { 0x00E8_DBE0 };
            let _ = dwm_set(
                hwnd,
                34,
                &border_color as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
        FreeLibrary(hmod);
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.wake_event.is_null() {
                CloseHandle(self.wake_event);
                self.wake_event = null_mut();
            }
            if !self.mutex.is_null() {
                CloseHandle(self.mutex);
                self.mutex = null_mut();
            }
        }
    }
}

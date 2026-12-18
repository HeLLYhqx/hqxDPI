use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    SetWindowLongPtrW, TrackPopupMenu, TranslateMessage, UnregisterClassW, GWLP_USERDATA, HICON,
    ICONINFO, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL,
    WM_RBUTTONUP, WNDCLASSEXW,
};

const TRAY_CLASS_NAME: &str = "hqxDPI_TrayWndClass";
const TRAY_ICON_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_TRAY_SET_ACTIVE: u32 = WM_APP + 2;

const CMD_SHOW_WINDOW: usize = 1001;
const CMD_TOGGLE_PROTECTION: usize = 1002;
const CMD_EXIT_APP: usize = 1003;

const TOOLTIP_ACTIVE: &str = "hqxDPI — Koruma Aktif";
const TOOLTIP_INACTIVE: &str = "hqxDPI — Durduruldu";

/// Events emitted by user interaction with the Windows system tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    ToggleProtection,
    ExitApp,
}

/// Manages a native Win32 system tray icon on a dedicated message-loop thread.
pub struct SystemTray {
    hwnd: AtomicIsize,
    thread: Mutex<Option<JoinHandle<()>>>,
    shut_down: AtomicBool,
    last_active: AtomicBool,
    main_hwnd: Arc<AtomicIsize>,
    egui_ctx: Arc<Mutex<Option<eframe::egui::Context>>>,
    wake_cond: Arc<Mutex<Option<Arc<(Mutex<u64>, Condvar)>>>>,
}

struct TrayState {
    tx: mpsc::Sender<TrayEvent>,
    active: bool,
    icon_active: HICON,
    icon_inactive: HICON,
    main_hwnd: Arc<AtomicIsize>,
    egui_ctx: Arc<Mutex<Option<eframe::egui::Context>>>,
    wake_cond: Arc<Mutex<Option<Arc<(Mutex<u64>, Condvar)>>>>,
}

impl TrayState {
    fn wake_gui(&self, restore_window: bool) {
        if restore_window {
            let raw = self.main_hwnd.load(Ordering::Acquire);
            if raw != 0 {
                crate::startup::restore_hwnd_win32(raw);
            }
        }
        if let Ok(guard) = self.wake_cond.lock() {
            if let Some(cond) = guard.as_ref() {
                if let Ok(mut seq) = cond.0.lock() {
                    *seq = seq.wrapping_add(1);
                    cond.1.notify_all();
                }
            }
        }
        if let Ok(guard) = self.egui_ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn fill_tooltip(dest: &mut [u16; 128], text: &str) {
    dest.fill(0);
    for (dst, src) in dest.iter_mut().take(127).zip(text.encode_utf16()) {
        *dst = src;
    }
}

/// Generates a 32x32 programmatic shield `HICON` in BGRA premultiplied alpha.
fn create_shield_icon(active: bool) -> Result<HICON, String> {
    const SIZE: i32 = 32;
    let (base_r, base_g, base_b) = if active {
        (0x10u8, 0xB9u8, 0x81u8) // Emerald green #10B981
    } else {
        (0x64u8, 0x74u8, 0x8Bu8) // Slate gray #64748B
    };
    let (border_r, border_g, border_b) = if active {
        (0x06u8, 0x7Au8, 0x56u8)
    } else {
        (0x3Fu8, 0x4Bu8, 0x5Cu8)
    };

    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Normalized coordinates in [-1, 1] x [-1, 1]
            let nx = (x as f32 + 0.5) / (SIZE as f32) * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / (SIZE as f32) * 2.0 - 1.0;
            let ax = nx.abs();

            // Shield silhouette:
            // Top curve gently arched around ny = -0.82, sides straight down to ny = 0.05,
            // then tapering smoothly to a point at ny = 0.88.
            let top_y = -0.84 + 0.10 * ax * ax;
            let max_x = if ny < 0.05 {
                0.76
            } else {
                let t = ((ny - 0.05) / 0.83).clamp(0.0, 1.0);
                0.76 * (1.0 - t * t)
            };

            let inside = ny >= top_y && ny <= 0.88 && ax <= max_x;
            if !inside {
                continue;
            }

            // Distance to edge for clean dark border
            let dist_top = ny - top_y;
            let dist_side = max_x - ax;
            let is_border = dist_top < 0.11 || dist_side < 0.11;

            // Inner glyph: crisp white checkmark when active, horizontal bar when inactive
            let is_glyph = if active {
                // Checkmark composed of two segments: (-0.34, 0.02)->(-0.08, 0.28) and (-0.08, 0.28)->(0.38, -0.26)
                let d1 = dist_to_segment(nx, ny, -0.34, 0.02, -0.08, 0.28);
                let d2 = dist_to_segment(nx, ny, -0.08, 0.28, 0.38, -0.26);
                d1.min(d2) < 0.105
            } else {
                ax <= 0.34 && (ny - 0.02).abs() <= 0.085
            };

            let (r, g, b, a) = if is_glyph {
                (255u8, 255u8, 255u8, 255u8)
            } else if is_border {
                (border_r, border_g, border_b, 255u8)
            } else {
                // Subtle vertical highlight toward top of shield
                let lift = ((0.5 - ny) * 14.0).clamp(-10.0, 18.0) as i32;
                let r = (base_r as i32 + lift).clamp(0, 255) as u8;
                let g = (base_g as i32 + lift).clamp(0, 255) as u8;
                let b = (base_b as i32 + lift).clamp(0, 255) as u8;
                (r, g, b, 255u8)
            };

            let idx = ((y * SIZE + x) * 4) as usize;
            // Windows 32-bit DIB uses BGRA order
            pixels[idx] = b;
            pixels[idx + 1] = g;
            pixels[idx + 2] = r;
            pixels[idx + 3] = a;
        }
    }

    unsafe {
        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            return Err("Tepsi ikonu için bellek DC oluşturulamadı.".to_string());
        }

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // Top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: (SIZE * SIZE * 4) as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        let mut bits_ptr: *mut c_void = null_mut();
        let color_bmp = CreateDIBSection(
            hdc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            null_mut(),
            0,
        );
        DeleteDC(hdc);

        if color_bmp.is_null() || bits_ptr.is_null() {
            if !color_bmp.is_null() {
                DeleteObject(color_bmp as HGDIOBJ);
            }
            return Err("Tepsi ikonu DIB oluşturulamadı.".to_string());
        }

        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits_ptr as *mut u8, pixels.len());

        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, null());
        if mask_bmp.is_null() {
            DeleteObject(color_bmp as HGDIOBJ);
            return Err("Tepsi ikonu maske bitmap oluşturulamadı.".to_string());
        }

        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };

        let hicon = CreateIconIndirect(&icon_info);
        DeleteObject(color_bmp as HGDIOBJ);
        DeleteObject(mask_bmp as HGDIOBJ);

        if hicon.is_null() {
            Err("Tepsi ikonu (HICON) oluşturulamadı.".to_string())
        } else {
            Ok(hicon)
        }
    }
}

fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-6 {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x1 + t * dx;
    let proj_y = y1 + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

unsafe fn build_nid(hwnd: HWND, icon: HICON, active: bool) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY_CALLBACK;
    nid.hIcon = icon;
    fill_tooltip(
        &mut nid.szTip,
        if active {
            TOOLTIP_ACTIVE
        } else {
            TOOLTIP_INACTIVE
        },
    );
    nid
}

unsafe fn show_context_menu(hwnd: HWND, state: &TrayState) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }

    let open_label = to_wide_null("hqxDPI Arayüzünü Aç");
    let toggle_label = to_wide_null(if state.active {
        "Korumayı Durdur"
    } else {
        "Korumayı Başlat"
    });
    let exit_label = to_wide_null("Tamamen Çık");

    AppendMenuW(menu, MF_STRING, CMD_SHOW_WINDOW, open_label.as_ptr());
    AppendMenuW(menu, MF_STRING, CMD_TOGGLE_PROTECTION, toggle_label.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, CMD_EXIT_APP, exit_label.as_ptr());

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);

    SetForegroundWindow(hwnd);
    let selected = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);

    match selected as usize {
        CMD_SHOW_WINDOW => {
            let _ = state.tx.send(TrayEvent::ShowWindow);
            state.wake_gui(true);
        }
        CMD_TOGGLE_PROTECTION => {
            let _ = state.tx.send(TrayEvent::ToggleProtection);
            state.wake_gui(false);
        }
        CMD_EXIT_APP => {
            let _ = state.tx.send(TrayEvent::ExitApp);
            state.wake_gui(false);
        }
        _ => {}
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState;

    match msg {
        WM_TRAY_CALLBACK => {
            if !state_ptr.is_null() {
                let state = &*state_ptr;
                let mouse_msg = (lparam as u32) & 0xFFFF;
                match mouse_msg {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                        let _ = state.tx.send(TrayEvent::ShowWindow);
                        state.wake_gui(true);
                    }
                    WM_RBUTTONUP => {
                        show_context_menu(hwnd, state);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_TRAY_SET_ACTIVE => {
            if !state_ptr.is_null() {
                let state = &mut *state_ptr;
                state.active = wparam != 0;
                let icon = if state.active {
                    state.icon_active
                } else {
                    state.icon_inactive
                };
                let nid = build_nid(hwnd, icon, state.active);
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = TRAY_ICON_ID;
            Shell_NotifyIconW(NIM_DELETE, &nid);

            if !state_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(state_ptr);
                if !state.icon_active.is_null() {
                    DestroyIcon(state.icon_active);
                }
                if !state.icon_inactive.is_null() {
                    DestroyIcon(state.icon_inactive);
                }
            }

            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl SystemTray {
    /// Creates and registers the system tray icon on a dedicated Win32 message-loop thread.
    pub fn new(initial_active: bool) -> Result<(Self, mpsc::Receiver<TrayEvent>), String> {
        let (event_tx, event_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, String>>();
        let main_hwnd = Arc::new(AtomicIsize::new(0));
        let egui_ctx: Arc<Mutex<Option<eframe::egui::Context>>> = Arc::new(Mutex::new(None));
        let wake_cond: Arc<Mutex<Option<Arc<(Mutex<u64>, Condvar)>>>> = Arc::new(Mutex::new(None));
        let t_main_hwnd = Arc::clone(&main_hwnd);
        let t_egui_ctx = Arc::clone(&egui_ctx);
        let t_wake_cond = Arc::clone(&wake_cond);

        let handle = thread::Builder::new()
            .name("hqxDPI-tray".to_string())
            .spawn(move || {
                let class_w = to_wide_null(TRAY_CLASS_NAME);
                let title_w = to_wide_null("hqxDPI Tray");

                let icon_active = match create_shield_icon(true) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let icon_inactive = match create_shield_icon(false) {
                    Ok(h) => h,
                    Err(e) => {
                        unsafe { DestroyIcon(icon_active) };
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };

                unsafe {
                    let hinstance = GetModuleHandleW(null());

                    let mut wc: WNDCLASSEXW = std::mem::zeroed();
                    wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
                    wc.lpfnWndProc = Some(tray_wnd_proc);
                    wc.hInstance = hinstance;
                    wc.lpszClassName = class_w.as_ptr();

                    let atom = RegisterClassExW(&wc);
                    if atom == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                        DestroyIcon(icon_active);
                        DestroyIcon(icon_inactive);
                        let _ = ready_tx.send(Err(format!(
                            "Tepsi pencere sınıfı kaydedilemedi (kod: {}).",
                            GetLastError()
                        )));
                        return;
                    }

                    let hwnd = CreateWindowExW(
                        0,
                        class_w.as_ptr(),
                        title_w.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        hinstance,
                        null(),
                    );

                    if hwnd.is_null() {
                        DestroyIcon(icon_active);
                        DestroyIcon(icon_inactive);
                        let _ = ready_tx.send(Err(format!(
                            "Tepsi gizli penceresi oluşturulamadı (kod: {}).",
                            GetLastError()
                        )));
                        return;
                    }

                    let state = Box::new(TrayState {
                        tx: event_tx,
                        active: initial_active,
                        icon_active,
                        icon_inactive,
                        main_hwnd: t_main_hwnd,
                        egui_ctx: t_egui_ctx,
                        wake_cond: t_wake_cond,
                    });
                    let state_ptr = Box::into_raw(state);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

                    let initial_icon = if initial_active {
                        icon_active
                    } else {
                        icon_inactive
                    };
                    let nid = build_nid(hwnd, initial_icon, initial_active);
                    if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
                        DestroyWindow(hwnd);
                        let _ = ready_tx.send(Err(
                            "Sistem tepsisi ikonu eklenemedi (Shell_NotifyIconW).".to_string(),
                        ));
                        return;
                    }

                    let _ = ready_tx.send(Ok(hwnd as isize));

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    UnregisterClassW(class_w.as_ptr(), hinstance);
                }
            })
            .map_err(|e| format!("Sistem tepsisi iş parçacığı başlatılamadı: {e}"))?;

        let hwnd_val = ready_rx
            .recv()
            .map_err(|_| "Sistem tepsisi başlatma yanıtı alınamadı.".to_string())??;

        Ok((
            Self {
                hwnd: AtomicIsize::new(hwnd_val),
                thread: Mutex::new(Some(handle)),
                shut_down: AtomicBool::new(false),
                last_active: AtomicBool::new(initial_active),
                main_hwnd,
                egui_ctx,
                wake_cond,
            },
            event_rx,
        ))
    }

    /// Binds the main Win32 HWND, Condvar wakeup signal, and egui Context so tray clicks
    /// immediately restore the window and wake a sleeping 0-FPS GUI loop in < 1 ms.
    pub fn bind_window_and_ctx(
        &self,
        hwnd: isize,
        ctx: eframe::egui::Context,
        cond: Arc<(Mutex<u64>, Condvar)>,
    ) {
        if hwnd != 0 {
            self.main_hwnd.store(hwnd, Ordering::Release);
        }
        if let Ok(mut guard) = self.egui_ctx.lock() {
            *guard = Some(ctx);
        }
        if let Ok(mut guard) = self.wake_cond.lock() {
            *guard = Some(cond);
        }
    }

    /// Updates the tray icon color and tooltip ONLY when active state changes.
    pub fn set_active(&self, active: bool) {
        if self.last_active.swap(active, Ordering::AcqRel) == active {
            return;
        }
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                PostMessageW(
                    raw as HWND,
                    WM_TRAY_SET_ACTIVE,
                    if active { 1 } else { 0 },
                    0,
                );
            }
        }
    }

    /// Fast, non-blocking tray icon removal used right before process exit.
    pub fn remove_icon_fast(&self) {
        if self.shut_down.swap(true, Ordering::SeqCst) {
            return;
        }
        let raw = self.hwnd.swap(0, Ordering::AcqRel);
        if raw != 0 {
            unsafe {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = raw as HWND;
                nid.uID = TRAY_ICON_ID;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                PostMessageW(raw as HWND, WM_CLOSE, 0, 0);
            }
        }
    }

    /// Cleanly removes the tray icon, destroys icons, and joins the tray message-loop thread.
    pub fn shutdown(&self) {
        if self.shut_down.swap(true, Ordering::SeqCst) {
            return;
        }
        let raw = self.hwnd.swap(0, Ordering::AcqRel);
        if raw != 0 {
            unsafe {
                PostMessageW(raw as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Ok(mut guard) = self.thread.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for SystemTray {
    fn drop(&mut self) {
        self.shutdown();
    }
}

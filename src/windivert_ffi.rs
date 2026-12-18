use std::ffi::{c_char, c_void, CStr, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{FreeLibrary, GetLastError, HMODULE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT,
    SERVICE_CONTROL_STOP, SERVICE_STATUS, SERVICE_STOP,
};

pub const WINDIVERT_LAYER_NETWORK: i32 = 0;
pub const WINDIVERT_SHUTDOWN_BOTH: i32 = 3;
pub const WINDIVERT_HELPER_NO_TCP_CHECKSUM: u64 = 0x08;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WinDivertAddress {
    pub timestamp: i64,
    pub bitfields: u64,
    pub data: [u8; 64],
}

const _: () = assert!(std::mem::size_of::<WinDivertAddress>() == 80);

impl WinDivertAddress {
    pub fn new_zeroed() -> Self {
        Self {
            timestamp: 0,
            bitfields: 0,
            data: [0u8; 64],
        }
    }

    /// Bit 17 in WinDivert 2.2 WINDIVERT_ADDRESS bitfield: Outbound flag.
    pub fn is_outbound(&self) -> bool {
        ((self.bitfields >> 17) & 1) != 0
    }

    /// Sets or clears Bit 17 (Outbound flag).
    pub fn set_outbound(&mut self, outbound: bool) {
        if outbound {
            self.bitfields |= 1u64 << 17;
        } else {
            self.bitfields &= !(1u64 << 17);
        }
    }

    /// Bit 20 in WinDivert 2.2 WINDIVERT_ADDRESS bitfield: IPv6 flag.
    pub fn is_ipv6(&self) -> bool {
        ((self.bitfields >> 20) & 1) != 0
    }

    /// Clears IPChecksum (21), TCPChecksum (22), and UDPChecksum (23) validity flags
    /// so WinDivertHelperCalcChecksums recomputes them cleanly.
    pub fn clear_checksum_flags(&mut self) {
        self.bitfields &= !((1u64 << 21) | (1u64 << 22) | (1u64 << 23));
    }

    /// Clears only the TCPChecksum (22) validity flag.
    pub fn clear_tcp_checksum_flag(&mut self) {
        self.bitfields &= !(1u64 << 22);
    }
}

type FnWinDivertOpen =
    unsafe extern "C" fn(*const c_char, i32, i16, u64) -> *mut c_void;
type FnWinDivertRecv = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    u32,
    *mut u32,
    *mut WinDivertAddress,
) -> i32;
type FnWinDivertSend = unsafe extern "C" fn(
    *mut c_void,
    *const c_void,
    u32,
    *mut u32,
    *const WinDivertAddress,
) -> i32;
type FnWinDivertShutdown = unsafe extern "C" fn(*mut c_void, i32) -> i32;
type FnWinDivertClose = unsafe extern "C" fn(*mut c_void) -> i32;
type FnWinDivertHelperCalcChecksums =
    unsafe extern "C" fn(*mut c_void, u32, *mut WinDivertAddress, u64) -> i32;
type FnWinDivertHelperCompileFilter = unsafe extern "C" fn(
    *const c_char,
    i32,
    *mut c_char,
    u32,
    *mut *const c_char,
    *mut u32,
) -> i32;

pub struct WinDivertLib {
    hmodule: HMODULE,
    fn_open: FnWinDivertOpen,
    fn_recv: FnWinDivertRecv,
    fn_send: FnWinDivertSend,
    fn_shutdown: FnWinDivertShutdown,
    fn_close: FnWinDivertClose,
    fn_calc_checksums: FnWinDivertHelperCalcChecksums,
    fn_compile_filter: FnWinDivertHelperCompileFilter,
}

unsafe impl Send for WinDivertLib {}
unsafe impl Sync for WinDivertLib {}

impl Drop for WinDivertLib {
    fn drop(&mut self) {
        if !self.hmodule.is_null() {
            unsafe {
                FreeLibrary(self.hmodule);
            }
            self.hmodule = std::ptr::null_mut();
        }
    }
}

fn to_wide_null(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

unsafe fn load_symbol<T: Copy>(hmodule: HMODULE, name: &[u8]) -> Result<T, String> {
    let proc = GetProcAddress(hmodule, name.as_ptr());
    match proc {
        Some(f) => Ok(std::mem::transmute_copy(&f)),
        None => {
            let sym = std::str::from_utf8(&name[..name.len().saturating_sub(1)])
                .unwrap_or("bilinmeyen");
            Err(format!("WinDivert.dll içinde '{sym}' fonksiyonu bulunamadı."))
        }
    }
}

fn candidate_dll_paths() -> Vec<PathBuf> {
    let exe = crate::config::exe_dir();
    vec![
        exe.join("drivers").join("WinDivert.dll"),
        exe.join("WinDivert.dll"),
        PathBuf::from(r"d:\hqxDPI\hqxDPI\drivers\WinDivert.dll"),
    ]
}

fn try_load_dll(path: &Path) -> Result<HMODULE, u32> {
    let wide = to_wide_null(path.as_os_str());
    let hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
    if hmod.is_null() {
        Err(unsafe { GetLastError() })
    } else {
        Ok(hmod)
    }
}

impl WinDivertLib {
    pub fn load() -> Result<Self, String> {
        let candidates = candidate_dll_paths();
        let mut last_err: Option<(PathBuf, u32)> = None;
        let mut loaded: Option<HMODULE> = None;

        for path in &candidates {
            if !path.exists() {
                continue;
            }
            match try_load_dll(path) {
                Ok(h) => {
                    loaded = Some(h);
                    break;
                }
                Err(code) => {
                    last_err = Some((path.clone(), code));
                }
            }
        }

        let hmodule = match loaded {
            Some(h) => h,
            None => {
                if let Some((path, code)) = last_err {
                    return Err(format!(
                        "WinDivert.dll yüklenemedi ({}): Win32 hata kodu {code}",
                        path.display()
                    ));
                }
                let searched: Vec<String> = candidates
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                return Err(format!(
                    "WinDivert.dll bulunamadı. Aranan konumlar: {}",
                    searched.join(", ")
                ));
            }
        };

        let result = unsafe {
            Ok(Self {
                hmodule,
                fn_open: load_symbol(hmodule, b"WinDivertOpen\0")?,
                fn_recv: load_symbol(hmodule, b"WinDivertRecv\0")?,
                fn_send: load_symbol(hmodule, b"WinDivertSend\0")?,
                fn_shutdown: load_symbol(hmodule, b"WinDivertShutdown\0")?,
                fn_close: load_symbol(hmodule, b"WinDivertClose\0")?,
                fn_calc_checksums: load_symbol(hmodule, b"WinDivertHelperCalcChecksums\0")?,
                fn_compile_filter: load_symbol(hmodule, b"WinDivertHelperCompileFilter\0")?,
            })
        };

        if result.is_err() {
            unsafe {
                FreeLibrary(hmodule);
            }
        }

        result
    }

    pub fn open(
        &self,
        filter: &str,
        layer: i32,
        priority: i16,
        flags: u64,
    ) -> Result<*mut c_void, String> {
        let c_filter =
            CString::new(filter).map_err(|_| "Filtre metni geçersiz NUL karakter içeriyor.".to_string())?;
        let handle = unsafe { (self.fn_open)(c_filter.as_ptr(), layer, priority, flags) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            let detail = match err {
                2 => "WinDivert64.sys sürücü dosyası bulunamadı",
                5 => "Erişim reddedildi (Yönetici olarak çalıştırılmalıdır)",
                87 => "Geçersiz WinDivert paket filtresi",
                577 => "Sürücü dijital imzası doğrulanamadı",
                1275 => "Sürücü yüklemesi sistem tarafından engellendi",
                _ => "Bilinmeyen sürücü hatası",
            };
            return Err(format!("WinDivertOpen başarısız (kod {err}): {detail}"));
        }
        Ok(handle)
    }

    pub fn recv(
        &self,
        handle: *mut c_void,
        buf: &mut [u8],
        addr: &mut WinDivertAddress,
    ) -> Result<usize, u32> {
        let mut recv_len: u32 = 0;
        let ok = unsafe {
            (self.fn_recv)(
                handle,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut recv_len,
                addr as *mut WinDivertAddress,
            )
        };
        if ok != 0 {
            Ok(recv_len as usize)
        } else {
            Err(unsafe { GetLastError() })
        }
    }

    pub fn send(
        &self,
        handle: *mut c_void,
        pkt: &[u8],
        addr: &WinDivertAddress,
    ) -> Result<usize, u32> {
        let mut send_len: u32 = 0;
        let ok = unsafe {
            (self.fn_send)(
                handle,
                pkt.as_ptr() as *const c_void,
                pkt.len() as u32,
                &mut send_len,
                addr as *const WinDivertAddress,
            )
        };
        if ok != 0 {
            Ok(send_len as usize)
        } else {
            Err(unsafe { GetLastError() })
        }
    }

    pub fn shutdown(&self, handle: *mut c_void, how: i32) -> bool {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return false;
        }
        unsafe { (self.fn_shutdown)(handle, how) != 0 }
    }

    pub fn close(&self, handle: *mut c_void) -> bool {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return false;
        }
        unsafe { (self.fn_close)(handle) != 0 }
    }

    pub fn calc_checksums(
        &self,
        pkt: &mut [u8],
        addr: &mut WinDivertAddress,
        flags: u64,
    ) -> bool {
        unsafe {
            (self.fn_calc_checksums)(
                pkt.as_mut_ptr() as *mut c_void,
                pkt.len() as u32,
                addr as *mut WinDivertAddress,
                flags,
            ) != 0
        }
    }

    pub fn compile_filter(&self, filter: &str, layer: i32) -> Result<(), String> {
        let c_filter =
            CString::new(filter).map_err(|_| "Filtre metni geçersiz NUL karakter içeriyor.".to_string())?;
        let mut err_ptr: *const c_char = std::ptr::null();
        let mut err_pos: u32 = 0;
        let ok = unsafe {
            (self.fn_compile_filter)(
                c_filter.as_ptr(),
                layer,
                std::ptr::null_mut(),
                0,
                &mut err_ptr,
                &mut err_pos,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            let msg = if !err_ptr.is_null() {
                unsafe { CStr::from_ptr(err_ptr) }
                    .to_string_lossy()
                    .into_owned()
            } else {
                "Bilinmeyen filtre sözdizimi hatası".to_string()
            };
            Err(format!("Filtre derleme hatası (konum {err_pos}): {msg}"))
        }
    }
}

/// Stops the kernel-mode `WinDivert` service via Win32 SCM so `WinDivert64.sys`
/// unloads cleanly from RAM when protection is stopped.
pub fn unload_windivert_driver() {
    let svc_name: Vec<u16> = "WinDivert".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return;
        }
        let svc = OpenServiceW(scm, svc_name.as_ptr(), SERVICE_STOP);
        if !svc.is_null() {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            let _ = ControlService(svc, SERVICE_CONTROL_STOP, &mut status);
            CloseServiceHandle(svc);
        }
        CloseServiceHandle(scm);
    }
}

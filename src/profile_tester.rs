use crate::config::{AppConfig, EngineStats, IspProfile, LogKind};
use crate::dpi_engine::DpiEngine;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_NO_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

#[derive(Debug, Clone)]
pub struct ProfileTestResult {
    pub profile: IspProfile,
    pub success: bool,
    pub latency_ms: Option<u64>,
    pub note: String,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WinHttpHandle(*mut c_void);

impl WinHttpHandle {
    fn new(raw: *mut c_void) -> Option<Self> {
        if raw.is_null() {
            None
        } else {
            Some(Self(raw))
        }
    }

    fn as_raw(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Performs a native WinHTTP HTTPS GET request with timeout and returns the elapsed milliseconds.
pub fn test_https_endpoint(host: &str, path: &str, timeout_ms: i32) -> Result<u64, String> {
    let start = Instant::now();

    let ua = to_wide_null("hqxDPI/1.0");
    let w_host = to_wide_null(host);
    let w_method = to_wide_null("GET");
    let w_path = to_wide_null(path);

    let h_session = WinHttpHandle::new(unsafe {
        WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    })
    .ok_or_else(|| format!("WinHttpOpen hatası (kod {})", unsafe { GetLastError() }))?;

    unsafe {
        WinHttpSetTimeouts(
            h_session.as_raw(),
            timeout_ms,
            timeout_ms,
            timeout_ms,
            timeout_ms,
        );
    }

    let h_connect =
        WinHttpHandle::new(unsafe { WinHttpConnect(h_session.as_raw(), w_host.as_ptr(), 443, 0) })
            .ok_or_else(|| format!("Bağlantı kurulamadı (kod {})", unsafe { GetLastError() }))?;

    let h_request = WinHttpHandle::new(unsafe {
        WinHttpOpenRequest(
            h_connect.as_raw(),
            w_method.as_ptr(),
            w_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })
    .ok_or_else(|| format!("İstek açılamadı (kod {})", unsafe { GetLastError() }))?;

    let sent = unsafe {
        WinHttpSendRequest(
            h_request.as_raw(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            0,
            0,
        )
    };
    if sent == 0 {
        let code = unsafe { GetLastError() };
        return Err(format!("TLS/HTTPS bağlantısı zaman aşımı veya engel (kod {code})"));
    }

    let received = unsafe { WinHttpReceiveResponse(h_request.as_raw(), std::ptr::null_mut()) };
    if received == 0 {
        let code = unsafe { GetLastError() };
        return Err(format!("Sunucudan yanıt alınamadı (kod {code})"));
    }

    let mut status_code: u32 = 0;
    let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
    let ok_status = unsafe {
        WinHttpQueryHeaders(
            h_request.as_raw(),
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut status_size,
            std::ptr::null_mut(),
        )
    };
    if ok_status == 0 || status_code == 0 {
        return Err("HTTP durum kodu okunamadı.".to_string());
    }

    Ok(start.elapsed().as_millis() as u64)
}

/// Automatically tests each candidate in `IspProfile::all_auto_test_candidates()` against
/// `discord.com/api/v9/experiments` while the DPI engine is running, applies the fastest
/// working profile (or restores the original if none succeeded), and returns all results.
pub fn run_auto_profile_test(
    engine: Arc<Mutex<DpiEngine>>,
    config: Arc<RwLock<AppConfig>>,
    stats: Arc<EngineStats>,
    on_progress: impl Fn(String) + Send + 'static,
) -> Vec<ProfileTestResult> {
    let original_profile = config
        .read()
        .map(|c| c.isp_profile)
        .unwrap_or(IspProfile::GeneralTurkey);

    let was_running = engine
        .lock()
        .map(|e| e.is_running())
        .unwrap_or(false);

    if !was_running {
        on_progress("Test için DPI motoru başlatılıyor...".to_string());
        let start_res = engine
            .lock()
            .map_err(|_| "Motor kilidi alınamadı.".to_string())
            .and_then(|mut e| e.start());
        if let Err(err) = start_res {
            on_progress(format!("Motor başlatılamadı: {err}"));
            stats.push_log(LogKind::Error, format!("Otomatik profil testi başlatılamadı: {err}"));
            return IspProfile::all_auto_test_candidates()
                .iter()
                .map(|&profile| ProfileTestResult {
                    profile,
                    success: false,
                    latency_ms: None,
                    note: format!("Motor başlatılamadı: {err}"),
                })
                .collect();
        }
    }

    let mut results = Vec::new();

    for &profile in IspProfile::all_auto_test_candidates() {
        on_progress(format!("Test ediliyor: {}...", profile.short_name()));

        if let Ok(mut cfg) = config.write() {
            cfg.isp_profile = profile;
        }
        if let Ok(mut eng) = engine.lock() {
            eng.notify_config_changed();
        }

        // Brief settle delay before probing
        std::thread::sleep(Duration::from_millis(300));

        match test_https_endpoint("discord.com", "/api/v9/experiments", 4500) {
            Ok(ms) => {
                let note = format!("Başarılı ({ms} ms)");
                stats.push_log(
                    LogKind::Info,
                    format!("Profil testi [{}]: {note}", profile.short_name()),
                );
                results.push(ProfileTestResult {
                    profile,
                    success: true,
                    latency_ms: Some(ms),
                    note,
                });
            }
            Err(err) => {
                stats.push_log(
                    LogKind::Error,
                    format!("Profil testi [{}] başarısız: {err}", profile.short_name()),
                );
                results.push(ProfileTestResult {
                    profile,
                    success: false,
                    latency_ms: None,
                    note: err,
                });
            }
        }
    }

    // Select fastest working profile, or restore original if none succeeded
    let best = results
        .iter()
        .filter(|r| r.success)
        .min_by_key(|r| r.latency_ms.unwrap_or(u64::MAX))
        .map(|r| (r.profile, r.latency_ms.unwrap_or(0)));

    let chosen_profile = match best {
        Some((prof, ms)) => {
            on_progress(format!(
                "En iyi profil seçildi: {} ({ms} ms)",
                prof.short_name()
            ));
            stats.push_log(
                LogKind::Info,
                format!("Otomatik test sonucu: {} ({ms} ms) seçildi.", prof.short_name()),
            );
            prof
        }
        None => {
            on_progress("Hiçbir profil bağlantı kuramadı; önceki profil geri yüklendi.".to_string());
            stats.push_log(
                LogKind::Error,
                "Otomatik profil testinde çalışan profil bulunamadı.",
            );
            original_profile
        }
    };

    if let Ok(mut cfg) = config.write() {
        cfg.isp_profile = chosen_profile;
        let _ = cfg.save();
    }

    if let Ok(mut eng) = engine.lock() {
        if was_running {
            eng.notify_config_changed();
        } else {
            eng.stop();
        }
    }

    results
}

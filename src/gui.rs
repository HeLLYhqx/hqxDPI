use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Layout,
    Margin, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportBuilder, ViewportCommand,
};

use crate::config::{
    exe_dir, AppConfig, CustomDpiParams, DnsMode, DohProvider, EngineStats, FilterMode,
    IpcRequest, IpcResponse, IspProfile, LogKind, PortRedirectProvider, StatsSnapshot,
    PRESET_DISCORD_DOMAINS, PRESET_ROBLOX_DOMAINS, PRESET_SOCIAL_TOOLS_DOMAINS,
    PROTECTED_ANTICHEAT_AND_BANK_DOMAINS,
};
use crate::dpi_engine::DpiEngine;
use crate::profile_tester::{run_auto_profile_test, ProfileTestResult};
use crate::service_ipc::{
    install_and_start_service, is_service_path_outdated, query_service_state,
    send_ipc_request_timeout, stop_and_remove_service, ServiceState,
};
use crate::startup::{
    apply_win11_titlebar_theme, find_main_app_hwnd, hide_hwnd_win32, is_hwnd_iconic,
    is_startup_enabled, restore_hwnd_win32, set_startup_enabled, SingleInstanceGuard,
};
use crate::tray::{SystemTray, TrayEvent};
use crate::ui_widgets::{
    draw_nav_icon, glass_card, ios_switch, mono, pill_badge, pro_input_bar, quantum_shield_orb,
    regular, segmented_two_way, semibold, setting_row_switch, telemetry_spark_tile,
    theme_toggle_button, traffic_pipeline_card, InputIcon, NavIcon, Palette,
};

const APP_VERSION: &str = "1.2.1";
const SPARK_LEN: usize = 24;

/// Launches the native `hqxDPI` desktop GUI window.
pub fn run_gui(
    start_minimized: bool,
    single_instance: Option<SingleInstanceGuard>,
) -> Result<(), String> {
    let icon = create_app_icon();

    let viewport = ViewportBuilder::default()
        .with_title("hqxDPI")
        .with_inner_size([960.0, 640.0])
        .with_min_inner_size([500.0, 540.0])
        .with_visible(true)
        .with_resizable(true)
        .with_icon(icon);

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "hqxDPI",
        native_options,
        Box::new(move |cc| {
            configure_fonts(&cc.egui_ctx);
            Ok(Box::new(HqxDpiApp::new(
                cc,
                start_minimized,
                single_instance,
            )))
        }),
    )
    .map_err(|e| format!("Arayüz başlatılamadı: {e}"))
}

/// Loads Windows Segoe UI Regular, Segoe UI Semibold, and Consolas for crisp Turkish typography.
fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe_ui".to_owned());
        }
    }

    let mut semibold_chain = Vec::new();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert(
            "segoe_ui_semibold".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        semibold_chain.push("segoe_ui_semibold".to_owned());
    }
    if fonts.font_data.contains_key("segoe_ui") {
        semibold_chain.push("segoe_ui".to_owned());
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for f in prop {
            if !semibold_chain.contains(f) {
                semibold_chain.push(f.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semibold_chain);

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "consolas".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

fn create_app_icon() -> egui::IconData {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let nx = (x as f32 + 0.5) / (SIZE as f32) * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / (SIZE as f32) * 2.0 - 1.0;
            let ax = nx.abs();

            let top_y = -0.84 + 0.10 * ax * ax;
            let max_x = if ny < 0.05 {
                0.76
            } else {
                let t = ((ny - 0.05) / 0.83).clamp(0.0, 1.0);
                0.76 * (1.0 - t * t)
            };

            if ny < top_y || ny > 0.88 || ax > max_x {
                continue;
            }

            let dist_top = ny - top_y;
            let dist_side = max_x - ax;
            let is_border = dist_top < 0.11 || dist_side < 0.11;

            let leg1 = (nx >= -0.34 && nx <= -0.05) && ((ny - (nx * 1.1 + 0.25)).abs() < 0.11);
            let leg2 = (nx >= -0.08 && nx <= 0.38) && ((ny - (-nx * 1.15 + 0.11)).abs() < 0.11);
            let is_check = leg1 || leg2;

            let (r, g, b, a) = if is_check {
                (248u8, 250u8, 252u8, 255u8)
            } else if is_border {
                (6u8, 95u8, 70u8, 255u8)
            } else {
                let t = ((ny + 0.84) / 1.72).clamp(0.0, 1.0);
                let r = (16.0 + (6.0 - 16.0) * t) as u8;
                let g = (185.0 + (182.0 - 185.0) * t) as u8;
                let b = (129.0 + (212.0 - 129.0) * t) as u8;
                (r, g, b, 255u8)
            };

            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = a;
        }
    }

    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    CommandDeck,
    Sites,
    IspDns,
    SettingsService,
    About,
}

impl ActiveTab {
    fn title_and_subtitle(&self) -> (&'static str, &'static str) {
        match self {
            Self::CommandDeck => (
                "Komuta Merkezi",
                "Cerrahi DPI parçalama, şifreli DNS ve oyun kalkanı canlı kontrol paneli",
            ),
            Self::Sites => (
                "Site Kalkanı",
                "Whitelist / Blacklist kuralları ve yerleşik Anti-Cheat koruma listesi",
            ),
            Self::IspDns => (
                "İSS & Şifreli DNS",
                "Türkiye İSS profilleri, otomatik hız testi ve RFC-8484 DoH güvenliği",
            ),
            Self::SettingsService => (
                "Sistem & Servis",
                "Sistem tepsisi, başlangıç görevi, tema ve arka plan Windows hizmeti",
            ),
            Self::About => (
                "Hakkında & Lisanslar",
                "hqxDPI sürüm bilgileri ve açık kaynak uyumluluk metinleri",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LicenseView {
    HqxDpi,
    WinDivert,
}

#[derive(Debug, Clone)]
struct ToastNotice {
    is_error: bool,
    text: String,
    created_at: Instant,
}

enum BgTaskMsg {
    ServiceOpFinished {
        toast_err: bool,
        message: String,
        state: ServiceState,
        outdated: Option<String>,
        ipc_status: Option<IpcResponse>,
    },
    ServiceStatePolled {
        state: ServiceState,
        outdated: Option<String>,
        ipc_status: Option<IpcResponse>,
    },
    StartupOpFinished {
        enabled: bool,
        result: Result<(), String>,
    },
    ProtectionOpFinished {
        from_service: bool,
        result: Result<(bool, Option<StatsSnapshot>, Option<String>), String>,
    },
    ConfigReloaded {
        result: Result<IpcResponse, String>,
    },
}

struct HqxDpiApp {
    config: Arc<RwLock<AppConfig>>,
    stats: Arc<EngineStats>,
    engine: Arc<Mutex<DpiEngine>>,
    tray: Option<SystemTray>,
    tray_rx: Option<Receiver<TrayEvent>>,
    _single_instance: Option<SingleInstanceGuard>,

    // Native Win32 HWND & 0.00% CPU hidden/tray Condvar wakeup
    main_hwnd: Arc<AtomicIsize>,
    window_hidden: Arc<AtomicBool>,
    wake_cond: Arc<(Mutex<u64>, Condvar)>,
    last_wake_seq: u64,
    hwnd_bound: bool,
    force_exit: bool,
    cleaned_up: bool,
    last_frame_end: Instant,

    // UI navigation & theme
    active_tab: ActiveTab,
    applied_dark_mode: Option<bool>,
    show_logs_drawer: bool,
    show_anticheat_list: bool,
    show_advanced_dpi: bool,

    // Rolling 24-second sparkline telemetry (sampled 1x/sec ONLY when visible & active)
    last_spark_sample: Instant,
    prev_dpi_count: u64,
    prev_dns_count: u64,
    prev_ac_count: u64,
    spark_dpi: VecDeque<u32>,
    spark_dns: VecDeque<u32>,
    spark_ac: VecDeque<u32>,

    // Service & IPC state
    service_state: ServiceState,
    service_engine_running: bool,
    service_stats: StatsSnapshot,
    outdated_service_path: Option<String>,
    last_service_poll: Instant,

    // Non-blocking background task channel (prevents any UI thread freeze)
    bg_tx: Sender<BgTaskMsg>,
    bg_rx: Receiver<BgTaskMsg>,
    service_busy: bool,
    service_busy_text: &'static str,
    service_poll_inflight: bool,
    startup_busy: bool,
    protection_busy: bool,

    // Site list UI state
    new_domain_input: String,
    domain_search: String,

    // Auto profile tester state
    testing_profiles: bool,
    profile_test_progress: Arc<Mutex<String>>,
    profile_test_rx: Option<Receiver<Vec<ProfileTestResult>>>,
    profile_test_results: Vec<ProfileTestResult>,

    // License viewer state
    license_view: LicenseView,
    license_hqxdpi_text: String,
    license_windivert_text: String,

    // Toast notification
    toast: Option<ToastNotice>,
}

impl HqxDpiApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        start_minimized: bool,
        single_instance: Option<SingleInstanceGuard>,
    ) -> Self {
        let mut cfg = AppConfig::load();
        cfg.run_at_startup = is_startup_enabled();
        let initial_dark = cfg.dark_mode;
        let should_autostart_engine = start_minimized && cfg.last_engine_running;

        let config = Arc::new(RwLock::new(cfg));
        let stats = Arc::new(EngineStats::default());
        let engine = Arc::new(Mutex::new(DpiEngine::new(
            Arc::clone(&config),
            Arc::clone(&stats),
        )));

        let service_state = query_service_state();
        let outdated_service_path = is_service_path_outdated();

        let mut service_engine_running = false;
        let mut service_stats = StatsSnapshot::default();
        let mut initial_toast: Option<ToastNotice> = None;

        if service_state == ServiceState::Running {
            if let Ok(resp) = send_ipc_request_timeout(&IpcRequest::GetStatus, 1_200) {
                service_engine_running = resp.engine_running;
                service_stats = resp.stats;
            }
        } else if should_autostart_engine {
            let start_res = engine
                .lock()
                .map_err(|_| "Motor kilidi alınamadı.".to_string())
                .and_then(|mut eng| eng.start());
            if let Err(err) = start_res {
                stats.push_log(LogKind::Error, format!("Otomatik başlatma hatası: {err}"));
                initial_toast = Some(ToastNotice {
                    is_error: true,
                    text: format!("Otomatik koruma başlatılamadı: {err}"),
                    created_at: Instant::now(),
                });
            }
        }

        let initial_active = if service_state == ServiceState::Running {
            service_engine_running
        } else {
            engine.lock().map(|e| e.is_running()).unwrap_or(false)
        };

        let main_hwnd = Arc::new(AtomicIsize::new(0));
        let window_hidden = Arc::new(AtomicBool::new(start_minimized));
        let wake_cond = Arc::new((Mutex::new(0u64), Condvar::new()));

        let (tray, tray_rx) = match SystemTray::new(initial_active) {
            Ok((t, rx)) => {
                t.bind_window_and_ctx(0, cc.egui_ctx.clone(), Arc::clone(&wake_cond));
                (Some(t), Some(rx))
            }
            Err(err) => {
                stats.push_log(LogKind::Error, format!("Sistem tepsisi hatası: {err}"));
                (None, None)
            }
        };

        if let Some(guard) = &single_instance {
            guard.spawn_wake_listener(
                Arc::clone(&main_hwnd),
                Arc::clone(&window_hidden),
                Arc::clone(&wake_cond),
                cc.egui_ctx.clone(),
            );
        }

        Palette::from_dark(initial_dark).apply_to_ctx(&cc.egui_ctx);

        let license_hqxdpi_text = load_license_file(
            "LICENSE-hqxDPI.txt",
            "hqxDPI — Apache License 2.0\nCopyright 2026 hqx (hqxDPI)\n\nDosya: licenses\\LICENSE-hqxDPI.txt",
        );
        let license_windivert_text = load_license_file(
            "LICENSE-WinDivert.txt",
            "WinDivert 2.2 — GNU LGPL v3.0\nhttps://github.com/basil00/WinDivert\n\nDosya: licenses\\LICENSE-WinDivert.txt",
        );

        let (bg_tx, bg_rx) = mpsc::channel();

        Self {
            config,
            stats,
            engine,
            tray,
            tray_rx,
            _single_instance: single_instance,
            main_hwnd,
            window_hidden,
            wake_cond,
            last_wake_seq: 0,
            hwnd_bound: false,
            force_exit: false,
            cleaned_up: false,
            last_frame_end: Instant::now(),
            active_tab: ActiveTab::CommandDeck,
            applied_dark_mode: Some(initial_dark),
            show_logs_drawer: false,
            show_anticheat_list: false,
            show_advanced_dpi: false,
            last_spark_sample: Instant::now(),
            prev_dpi_count: 0,
            prev_dns_count: 0,
            prev_ac_count: 0,
            spark_dpi: VecDeque::from(vec![0u32; SPARK_LEN]),
            spark_dns: VecDeque::from(vec![0u32; SPARK_LEN]),
            spark_ac: VecDeque::from(vec![0u32; SPARK_LEN]),
            service_state,
            service_engine_running,
            service_stats,
            outdated_service_path,
            last_service_poll: Instant::now(),
            bg_tx,
            bg_rx,
            service_busy: false,
            service_busy_text: "",
            service_poll_inflight: false,
            startup_busy: false,
            protection_busy: false,
            new_domain_input: String::new(),
            domain_search: String::new(),
            testing_profiles: false,
            profile_test_progress: Arc::new(Mutex::new(String::new())),
            profile_test_rx: None,
            profile_test_results: Vec::new(),
            license_view: LicenseView::HqxDpi,
            license_hqxdpi_text,
            license_windivert_text,
            toast: initial_toast,
        }
    }

    fn ensure_hwnd_bound(&mut self, ctx: &egui::Context) {
        if self.hwnd_bound {
            return;
        }
        let raw = find_main_app_hwnd();
        if raw != 0 {
            self.main_hwnd.store(raw, Ordering::Release);
            if let Some(tray) = &self.tray {
                tray.bind_window_and_ctx(raw, ctx.clone(), Arc::clone(&self.wake_cond));
            }
            let dark = self.config.read().map(|c| c.dark_mode).unwrap_or(true);
            apply_win11_titlebar_theme(raw, dark);
            if self.window_hidden.load(Ordering::Relaxed) {
                hide_hwnd_win32(raw);
            }
            self.hwnd_bound = true;
        }
    }

    fn sleep_while_hidden_or_minimized(&mut self) {
        if let Ok(guard) = self.wake_cond.0.lock() {
            if *guard != self.last_wake_seq {
                self.last_wake_seq = *guard;
                return;
            }
            if let Ok((new_guard, _)) = self
                .wake_cond
                .1
                .wait_timeout(guard, Duration::from_millis(80))
            {
                self.last_wake_seq = *new_guard;
            }
        } else {
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    fn sample_sparklines(&mut self, snap: &StatsSnapshot) {
        if self.last_spark_sample.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_spark_sample = Instant::now();

        let d_dpi = snap.sni_fragmented.saturating_sub(self.prev_dpi_count) as u32;
        let d_dns = snap.dns_queries_protected.saturating_sub(self.prev_dns_count) as u32;
        let d_ac = snap.anticheat_bypassed.saturating_sub(self.prev_ac_count) as u32;

        self.prev_dpi_count = snap.sni_fragmented;
        self.prev_dns_count = snap.dns_queries_protected;
        self.prev_ac_count = snap.anticheat_bypassed;

        push_spark(&mut self.spark_dpi, d_dpi);
        push_spark(&mut self.spark_dns, d_dns);
        push_spark(&mut self.spark_ac, d_ac);
    }

    fn is_service_mode(&self) -> bool {
        self.service_state == ServiceState::Running
    }

    fn local_engine_running(&self) -> bool {
        self.engine
            .try_lock()
            .map(|e| e.is_running())
            .unwrap_or(false)
    }

    fn is_protection_active(&self) -> bool {
        if self.is_service_mode() {
            self.service_engine_running
        } else {
            self.local_engine_running()
        }
    }

    fn current_stats(&self) -> StatsSnapshot {
        if self.is_service_mode() {
            self.service_stats.clone()
        } else {
            self.stats.snapshot()
        }
    }

    fn set_toast(&mut self, is_error: bool, text: impl Into<String>) {
        self.toast = Some(ToastNotice {
            is_error,
            text: text.into(),
            created_at: Instant::now(),
        });
    }

    fn sync_tray_icon(&self) {
        if let Some(tray) = &self.tray {
            tray.set_active(self.is_protection_active());
        }
    }

    fn persist_and_notify_config(&mut self, ctx: &egui::Context) {
        let save_res = self
            .config
            .read()
            .map_err(|_| "Yapılandırma kilidi okunamadı.".to_string())
            .and_then(|cfg| cfg.save());

        if let Err(err) = save_res {
            self.set_toast(true, err);
            return;
        }

        if self.is_service_mode() {
            let tx = self.bg_tx.clone();
            let wake_ctx = ctx.clone();
            std::thread::Builder::new()
                .name("hqxDPI-ipc-reload".to_string())
                .spawn(move || {
                    let result = send_ipc_request_timeout(&IpcRequest::ReloadConfig, 1_500);
                    let _ = tx.send(BgTaskMsg::ConfigReloaded { result });
                    wake_ctx.request_repaint();
                })
                .ok();
        } else if let Ok(mut eng) = self.engine.lock() {
            eng.notify_config_changed();
        }
    }

    fn toggle_protection(&mut self, ctx: &egui::Context) {
        if self.protection_busy || self.service_busy {
            return;
        }
        self.protection_busy = true;

        let tx = self.bg_tx.clone();
        let wake_ctx = ctx.clone();

        if self.is_service_mode() {
            let req = if self.service_engine_running {
                IpcRequest::Stop
            } else {
                IpcRequest::Start
            };
            std::thread::Builder::new()
                .name("hqxDPI-toggle-prot".to_string())
                .spawn(move || {
                    let result = match send_ipc_request_timeout(&req, 2_000) {
                        Ok(resp) => {
                            let warn = if !resp.ok && !resp.message.is_empty() {
                                Some(resp.message)
                            } else {
                                None
                            };
                            Ok((resp.engine_running, Some(resp.stats), warn))
                        }
                        Err(err) => Err(format!("Servis komutu başarısız: {err}")),
                    };
                    let _ = tx.send(BgTaskMsg::ProtectionOpFinished {
                        from_service: true,
                        result,
                    });
                    wake_ctx.request_repaint();
                })
                .ok();
        } else {
            let engine = Arc::clone(&self.engine);
            std::thread::Builder::new()
                .name("hqxDPI-toggle-prot".to_string())
                .spawn(move || {
                    let result = match engine.lock() {
                        Ok(mut eng) => {
                            if eng.is_running() {
                                eng.stop();
                                Ok((false, None, None))
                            } else {
                                eng.start()
                                    .map(|()| (true, None, None))
                                    .map_err(|err| format!("Koruma başlatılamadı: {err}"))
                            }
                        }
                        Err(_) => Err("Motor kilidi alınamadı.".to_string()),
                    };
                    let _ = tx.send(BgTaskMsg::ProtectionOpFinished {
                        from_service: false,
                        result,
                    });
                    wake_ctx.request_repaint();
                })
                .ok();
        }
    }

    fn spawn_service_refresh(&mut self, ctx: &egui::Context) {
        if self.service_poll_inflight || self.service_busy {
            return;
        }
        self.service_poll_inflight = true;
        self.last_service_poll = Instant::now();

        let tx = self.bg_tx.clone();
        let wake_ctx = ctx.clone();

        std::thread::Builder::new()
            .name("hqxDPI-svc-poll".to_string())
            .spawn(move || {
                let state = query_service_state();
                let outdated = is_service_path_outdated();
                let ipc_status = if state == ServiceState::Running {
                    send_ipc_request_timeout(&IpcRequest::GetStatus, 800).ok()
                } else {
                    None
                };
                let _ = tx.send(BgTaskMsg::ServiceStatePolled {
                    state,
                    outdated,
                    ipc_status,
                });
                wake_ctx.request_repaint();
            })
            .ok();
    }

    fn handle_install_or_update_service(&mut self, ctx: &egui::Context) {
        if self.service_busy {
            return;
        }
        if let Ok(cfg) = self.config.read() {
            let _ = cfg.save();
        }

        self.service_busy = true;
        self.service_busy_text = "Servis kuruluyor ve başlatılıyor...";

        let engine = Arc::clone(&self.engine);
        let tx = self.bg_tx.clone();
        let wake_ctx = ctx.clone();

        std::thread::Builder::new()
            .name("hqxDPI-svc-install".to_string())
            .spawn(move || {
                if let Ok(mut eng) = engine.lock() {
                    if eng.is_running() {
                        eng.stop();
                    }
                }
                let op_res = install_and_start_service();
                let state = query_service_state();
                let outdated = is_service_path_outdated();
                let ipc_status = if state == ServiceState::Running {
                    send_ipc_request_timeout(&IpcRequest::GetStatus, 1_200).ok()
                } else {
                    None
                };
                let (toast_err, message) = match op_res {
                    Ok(msg) => (false, msg),
                    Err(err) => (true, format!("Servis kurulum hatası: {err}")),
                };
                let _ = tx.send(BgTaskMsg::ServiceOpFinished {
                    toast_err,
                    message,
                    state,
                    outdated,
                    ipc_status,
                });
                wake_ctx.request_repaint();
            })
            .ok();
    }

    fn handle_remove_service(&mut self, ctx: &egui::Context) {
        if self.service_busy {
            return;
        }
        self.service_busy = true;
        self.service_busy_text = "Servis durduruluyor ve kaldırılıyor...";

        let tx = self.bg_tx.clone();
        let wake_ctx = ctx.clone();

        std::thread::Builder::new()
            .name("hqxDPI-svc-remove".to_string())
            .spawn(move || {
                let op_res = stop_and_remove_service();
                let state = query_service_state();
                let outdated = is_service_path_outdated();
                let ipc_status = if state == ServiceState::Running {
                    send_ipc_request_timeout(&IpcRequest::GetStatus, 800).ok()
                } else {
                    None
                };
                let (toast_err, message) = match op_res {
                    Ok(msg) => (false, msg),
                    Err(err) => (true, format!("Servis kaldırma hatası: {err}")),
                };
                let _ = tx.send(BgTaskMsg::ServiceOpFinished {
                    toast_err,
                    message,
                    state,
                    outdated,
                    ipc_status,
                });
                wake_ctx.request_repaint();
            })
            .ok();
    }

    fn start_auto_profile_test(&mut self, ctx: &egui::Context) {
        if self.testing_profiles {
            return;
        }
        if self.is_service_mode() {
            self.set_toast(
                true,
                "Otomatik profil testi için önce arka plan servisini geçici olarak durdurun.",
            );
            return;
        }

        let (tx, rx) = mpsc::channel();
        self.testing_profiles = true;
        self.profile_test_rx = Some(rx);
        self.profile_test_results.clear();
        if let Ok(mut p) = self.profile_test_progress.lock() {
            *p = "İSS profilleri analiz ediliyor...".to_string();
        }

        let eng = Arc::clone(&self.engine);
        let cfg = Arc::clone(&self.config);
        let st = Arc::clone(&self.stats);
        let prog = Arc::clone(&self.profile_test_progress);
        let wake_ctx = ctx.clone();
        let wake_ctx_done = ctx.clone();

        std::thread::Builder::new()
            .name("hqxDPI-profile-test".to_string())
            .spawn(move || {
                let results = run_auto_profile_test(eng, cfg, st, move |msg| {
                    if let Ok(mut guard) = prog.lock() {
                        *guard = msg;
                    }
                    wake_ctx.request_repaint();
                });
                let _ = tx.send(results);
                wake_ctx_done.request_repaint();
            })
            .ok();
    }

    fn poll_profile_test_results(&mut self, ctx: &egui::Context) {
        if !self.testing_profiles {
            return;
        }
        let received = self
            .profile_test_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());

        if let Some(results) = received {
            self.testing_profiles = false;
            self.profile_test_rx = None;

            let best = results
                .iter()
                .filter(|r| r.success)
                .min_by_key(|r| r.latency_ms.unwrap_or(u64::MAX))
                .cloned();

            self.profile_test_results = results;

            if let Some(winner) = best {
                if let Ok(mut cfg) = self.config.write() {
                    cfg.isp_profile = winner.profile;
                }
                self.persist_and_notify_config(ctx);
                let ms_text = winner
                    .latency_ms
                    .map(|m| format!("{m} ms"))
                    .unwrap_or_else(|| "Hızlı".to_string());
                self.set_toast(
                    false,
                    format!(
                        "En uygun profil otomatik seçildi: {} ({ms_text})",
                        winner.profile.short_name()
                    ),
                );
            } else {
                self.set_toast(
                    true,
                    "Çalışan profil bulunamadı. İnternet bağlantınızı veya Şifreli DNS ayarını kontrol edin.",
                );
            }
        }
    }

    fn show_and_focus_window(&mut self, ctx: &egui::Context) {
        self.window_hidden.store(false, Ordering::SeqCst);
        let raw = self.main_hwnd.load(Ordering::Acquire);
        if raw != 0 {
            restore_hwnd_win32(raw);
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn shutdown_cleanly(&mut self) {
        if self.cleaned_up {
            return;
        }
        self.cleaned_up = true;

        if let Ok(mut eng) = self.engine.lock() {
            if eng.is_running() {
                eng.stop();
            }
        }
        if let Ok(cfg) = self.config.read() {
            let _ = cfg.save();
        }
        if let Some(tray) = &self.tray {
            tray.remove_icon_fast();
        }
    }

    fn exit_process_immediately(&mut self) -> ! {
        self.shutdown_cleanly();
        std::process::exit(0);
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        let mut pending = Vec::new();
        if let Some(rx) = &self.tray_rx {
            while let Ok(ev) = rx.try_recv() {
                pending.push(ev);
            }
        }
        for ev in pending {
            match ev {
                TrayEvent::ShowWindow => self.show_and_focus_window(ctx),
                TrayEvent::ToggleProtection => self.toggle_protection(ctx),
                TrayEvent::ExitApp => {
                    self.force_exit = true;
                    self.exit_process_immediately();
                }
            }
        }

        // Drain completed async background tasks (service ops, IPC polls, startup, toggle)
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgTaskMsg::ServiceOpFinished {
                    toast_err,
                    message,
                    state,
                    outdated,
                    ipc_status,
                } => {
                    self.service_busy = false;
                    self.service_busy_text = "";
                    self.service_state = state;
                    self.outdated_service_path = outdated;
                    if let Some(resp) = ipc_status {
                        self.service_engine_running = resp.engine_running;
                        self.service_stats = resp.stats;
                    } else if state != ServiceState::Running {
                        self.service_engine_running = false;
                    }
                    self.last_service_poll = Instant::now();
                    self.sync_tray_icon();
                    self.set_toast(toast_err, message);
                }
                BgTaskMsg::ServiceStatePolled {
                    state,
                    outdated,
                    ipc_status,
                } => {
                    self.service_poll_inflight = false;
                    self.service_state = state;
                    self.outdated_service_path = outdated;
                    if state == ServiceState::Running {
                        if let Ok(mut eng) = self.engine.try_lock() {
                            if eng.is_running() {
                                eng.stop();
                            }
                        }
                        if let Some(resp) = ipc_status {
                            self.service_engine_running = resp.engine_running;
                            self.service_stats = resp.stats;
                        }
                    } else {
                        self.service_engine_running = false;
                    }
                    self.last_service_poll = Instant::now();
                    self.sync_tray_icon();
                }
                BgTaskMsg::StartupOpFinished { enabled, result } => {
                    self.startup_busy = false;
                    match result {
                        Ok(()) => {
                            if let Ok(mut cfg) = self.config.write() {
                                cfg.run_at_startup = enabled;
                            }
                            self.persist_and_notify_config(ctx);
                            self.set_toast(
                                false,
                                if enabled {
                                    "Windows başlangıcında otomatik başlatma açıldı."
                                } else {
                                    "Windows başlangıcında otomatik başlatma kapatıldı."
                                },
                            );
                        }
                        Err(err) => {
                            self.set_toast(true, format!("Başlangıç ayarı uygulanamadı: {err}"));
                        }
                    }
                }
                BgTaskMsg::ProtectionOpFinished {
                    from_service,
                    result,
                } => {
                    self.protection_busy = false;
                    match result {
                        Ok((now_running, maybe_stats, maybe_warn)) => {
                            if from_service {
                                self.service_engine_running = now_running;
                                if let Some(st) = maybe_stats {
                                    self.service_stats = st;
                                }
                            }
                            if let Ok(mut cfg) = self.config.write() {
                                cfg.last_engine_running = now_running;
                                let _ = cfg.save();
                            }
                            if let Some(warn) = maybe_warn {
                                self.set_toast(true, warn);
                            }
                        }
                        Err(err) => self.set_toast(true, err),
                    }
                    self.sync_tray_icon();
                }
                BgTaskMsg::ConfigReloaded { result } => match result {
                    Ok(resp) => {
                        self.service_engine_running = resp.engine_running;
                        self.service_stats = resp.stats;
                        self.sync_tray_icon();
                    }
                    Err(err) => {
                        self.set_toast(true, format!("Servise ayar iletilemedi: {err}"));
                    }
                },
            }
        }

        self.poll_profile_test_results(ctx);

        if self.is_service_mode()
            && !self.window_hidden.load(Ordering::Relaxed)
            && self.last_service_poll.elapsed() >= Duration::from_secs(3)
        {
            self.spawn_service_refresh(ctx);
        }

        if let Some(toast) = &self.toast {
            let ttl = if toast.is_error {
                Duration::from_secs(12)
            } else {
                Duration::from_secs(5)
            };
            if toast.created_at.elapsed() >= ttl {
                self.toast = None;
            }
        }
    }
}

impl Drop for HqxDpiApp {
    fn drop(&mut self) {
        self.shutdown_cleanly();
    }
}

impl eframe::App for HqxDpiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_hwnd_bound(ctx);
        self.poll_events(ctx);

        // 1. Bulletproof Window Close (X) handling
        if ctx.input(|i| i.viewport().close_requested()) {
            let minimize_to_tray = self
                .config
                .read()
                .map(|c| c.minimize_to_tray_on_close)
                .unwrap_or(false);

            if !self.force_exit && minimize_to_tray {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.clear_animations();
                self.window_hidden.store(true, Ordering::SeqCst);
                let raw = self.main_hwnd.load(Ordering::Acquire);
                if raw != 0 {
                    hide_hwnd_win32(raw);
                }
                return;
            } else {
                self.exit_process_immediately();
            }
        }

        // 2. Guaranteed 0.00% CPU Guard for BOTH System Tray (hidden) AND Taskbar Minimize
        let raw_hwnd = self.main_hwnd.load(Ordering::Acquire);
        let screen = ctx.screen_rect();
        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false))
            || is_hwnd_iconic(raw_hwnd)
            || screen.width() < 40.0
            || screen.height() < 40.0;

        if self.window_hidden.load(Ordering::Relaxed) || is_minimized {
            // Clear any mid-flight animations so egui never requests 0ms repaints while invisible,
            // and block cleanly on our Condvar (instant <1ms wake on tray click, 0.00% CPU idle).
            ctx.clear_animations();
            self.sleep_while_hidden_or_minimized();
            return;
        }

        // 3. Apply Dark/Light theme + Windows 11 native seamless DWM titlebar
        let dark_mode = self.config.read().map(|c| c.dark_mode).unwrap_or(true);
        if self.applied_dark_mode != Some(dark_mode) {
            Palette::from_dark(dark_mode).apply_to_ctx(ctx);
            apply_win11_titlebar_theme(raw_hwnd, dark_mode);
            self.applied_dark_mode = Some(dark_mode);
        }
        let p = Palette::from_dark(dark_mode);

        // 4. Responsive Navigation Shell
        let is_narrow = screen.width() < 680.0;
        if is_narrow {
            self.render_top_dock(ctx, p);
        } else {
            self.render_glass_rail(ctx, p);
        }

        // 5. Main Bento Canvas with Executive Top Header Bar
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg_canvas)
                    .inner_margin(Margin::symmetric(if is_narrow { 14 } else { 24 }, 18)),
            )
            .show(ctx, |ui| {
                self.render_executive_header(ui, p, is_narrow);
                ui.add_space(12.0);

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_toast(ui, p);
                        match self.active_tab {
                            ActiveTab::CommandDeck => {
                                self.render_tab_command_deck(ui, p, is_narrow)
                            }
                            ActiveTab::Sites => self.render_tab_sites(ui, p),
                            ActiveTab::IspDns => self.render_tab_isp_dns(ui, p, ctx),
                            ActiveTab::SettingsService => {
                                self.render_tab_settings_service(ui, p)
                            }
                            ActiveTab::About => self.render_tab_about(ui, p),
                        }
                    });
            });

        // 6. Event-Driven Repaint & 60 FPS Animation Cap (0.0% idle even with NVIDIA VSync OFF)
        if self.testing_profiles {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if self.is_protection_active() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        if ctx.has_requested_repaint() {
            let elapsed = self.last_frame_end.elapsed();
            if elapsed < Duration::from_millis(16) {
                std::thread::sleep(Duration::from_millis(16) - elapsed);
            }
        }
        self.last_frame_end = Instant::now();
    }
}

// ============================================================================
// Executive Top Header Bar & Pro Sidebar Rail
// ============================================================================

impl HqxDpiApp {
    fn render_executive_header(&mut self, ui: &mut Ui, p: Palette, is_narrow: bool) {
        let (title, subtitle) = self.active_tab.title_and_subtitle();
        let active = self.is_protection_active();
        let service_mode = self.is_service_mode();
        let dark = self.config.read().map(|c| c.dark_mode).unwrap_or(true);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(semibold(title, if is_narrow { 17.0 } else { 20.0 }, p.text_primary));
                if !is_narrow {
                    ui.label(regular(subtitle, 11.8, p.text_muted));
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                // Instant Vector Sun/Moon Theme Toggle
                if theme_toggle_button(ui, dark, p).clicked() {
                    if let Ok(mut cfg) = self.config.write() {
                        cfg.dark_mode = !cfg.dark_mode;
                    }
                    let ctx = ui.ctx().clone();
                    self.persist_and_notify_config(&ctx);
                }

                // Quick Protection Toggle Pill (accessible from ANY tab!)
                let mut quick_on = active;
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, if active { p.emerald.gamma_multiply(0.55) } else { p.border }))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(semibold(
                                if active { "Koruma Açık" } else { "Koruma Kapalı" },
                                11.5,
                                if active { p.emerald } else { p.text_muted },
                            ));
                            if ios_switch(ui, &mut quick_on, p.emerald, p).changed() {
                                let ctx = ui.ctx().clone();
                                self.toggle_protection(&ctx);
                            }
                        });
                    });

                if !is_narrow {
                    let (mode_txt, fg, bg) = if service_mode {
                        ("SERVİS MODU", p.cyan, p.cyan_soft)
                    } else {
                        ("UYGULAMA MODU", p.text_muted, p.bg_card_alt)
                    };
                    pill_badge(ui, mode_txt, fg, bg);
                }
            });
        });

        ui.add_space(6.0);
        let line_rect = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                egui::Pos2::new(line_rect.left(), line_rect.top()),
                egui::Pos2::new(line_rect.right(), line_rect.top()),
            ],
            Stroke::new(1.0_f32, p.border_subtle),
        );
    }

    fn render_glass_rail(&mut self, ctx: &egui::Context, p: Palette) {
        let domain_count = self
            .config
            .read()
            .map(|c| match c.filter_mode {
                FilterMode::WhitelistOnly => c.whitelist.len(),
                FilterMode::AllExceptBlacklist => c.blacklist.len(),
            })
            .unwrap_or(0);

        egui::SidePanel::left("hqx_glass_rail")
            .resizable(false)
            .exact_width(218.0)
            .frame(
                Frame::new()
                    .fill(p.bg_rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| {
                // Brand Identity
                let active = self.is_protection_active();
                ui.horizontal(|ui| {
                    let (badge_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    let accent = if active { p.emerald } else { p.indigo };
                    ui.painter().rect_filled(badge_rect, CornerRadius::same(10), accent);
                    draw_nav_icon(ui.painter(), badge_rect.center(), NavIcon::Shield, Color32::WHITE);

                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(semibold("hqxDPI", 16.5, p.text_primary));
                            pill_badge(ui, "PRO", p.cyan, p.cyan_soft);
                        });
                        ui.label(mono(format!("v{APP_VERSION} • Cerrahi Motor"), 9.8, p.text_muted));
                    });
                });

                ui.add_space(20.0);

                let sections: [(&str, &[(ActiveTab, NavIcon, &str, Option<usize>)]); 3] = [
                    (
                        "KONTROL",
                        &[(ActiveTab::CommandDeck, NavIcon::Shield, "Komuta Merkezi", None)],
                    ),
                    (
                        "AĞ & FİLTRE",
                        &[
                            (ActiveTab::Sites, NavIcon::Filter, "Site Kalkanı", Some(domain_count)),
                            (ActiveTab::IspDns, NavIcon::Signal, "İSS & Şifreli DNS", None),
                        ],
                    ),
                    (
                        "SİSTEM",
                        &[
                            (ActiveTab::SettingsService, NavIcon::Sliders, "Sistem & Servis", None),
                            (ActiveTab::About, NavIcon::Info, "Hakkında", None),
                        ],
                    ),
                ];

                for (sec_idx, (section_title, items)) in sections.iter().enumerate() {
                    if sec_idx > 0 {
                        ui.add_space(10.0);
                    }
                    ui.label(semibold(*section_title, 10.0, p.text_muted));
                    ui.add_space(5.0);

                    for &(tab, icon, label, badge_num) in *items {
                        let selected = self.active_tab == tab;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(190.0, 38.0), Sense::click());
                        let hovered = resp.hovered();

                        if ui.is_rect_visible(rect) {
                            let painter = ui.painter();
                            let fill = if selected {
                                p.emerald_soft
                            } else if hovered {
                                p.bg_card_alt
                            } else {
                                Color32::TRANSPARENT
                            };
                            painter.rect_filled(rect, CornerRadius::same(10), fill);

                            if selected {
                                let bar = egui::Rect::from_min_size(
                                    egui::Pos2::new(rect.left() + 3.0, rect.top() + 8.0),
                                    Vec2::new(3.5, rect.height() - 16.0),
                                );
                                painter.rect_filled(bar, CornerRadius::same(2), p.emerald);
                            }

                            let fg = if selected {
                                p.emerald
                            } else if hovered {
                                p.text_primary
                            } else {
                                p.text_secondary
                            };
                            draw_nav_icon(
                                painter,
                                egui::Pos2::new(rect.left() + 23.0, rect.center().y),
                                icon,
                                fg,
                            );
                            painter.text(
                                egui::Pos2::new(rect.left() + 42.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                egui::FontId::new(13.0, egui::FontFamily::Name("semibold".into())),
                                fg,
                            );

                            if let Some(cnt) = badge_num {
                                let b_rect = egui::Rect::from_min_size(
                                    egui::Pos2::new(rect.right() - 34.0, rect.center().y - 9.0),
                                    Vec2::new(26.0, 18.0),
                                );
                                painter.rect_filled(
                                    b_rect,
                                    CornerRadius::same(9),
                                    if selected { p.emerald.gamma_multiply(0.25) } else { p.bg_card_alt },
                                );
                                painter.text(
                                    b_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    cnt.to_string(),
                                    egui::FontId::new(10.5, egui::FontFamily::Monospace),
                                    if selected { p.emerald } else { p.text_muted },
                                );
                            }
                        }

                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.active_tab = tab;
                            if tab == ActiveTab::SettingsService {
                                self.spawn_service_refresh(ctx);
                            }
                        }
                        ui.add_space(3.0);
                    }
                }

                // Bottom Status Telemetry Pill
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    let service_mode = self.is_service_mode();
                    let (dot, bg, title, sub) = if service_mode && active {
                        (p.cyan, p.cyan_soft, "Servis Aktif", "Arka planda kesintisiz")
                    } else if active {
                        (p.emerald, p.emerald_soft, "Koruma Aktif", "WinDivert 2.2 devrede")
                    } else {
                        (p.text_muted, p.bg_card, "Beklemede", "Sürücü bellekten temiz")
                    };

                    let (rect, _) = ui.allocate_exact_size(Vec2::new(190.0, 52.0), Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(12), bg);
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(12),
                            Stroke::new(1.0_f32, dot.gamma_multiply(0.45)),
                            egui::StrokeKind::Inside,
                        );
                        painter.circle_filled(egui::Pos2::new(rect.left() + 15.0, rect.top() + 18.0), 4.2, dot);
                        painter.text(
                            egui::Pos2::new(rect.left() + 26.0, rect.top() + 18.0),
                            egui::Align2::LEFT_CENTER,
                            title,
                            egui::FontId::new(12.2, egui::FontFamily::Name("semibold".into())),
                            dot,
                        );
                        painter.text(
                            egui::Pos2::new(rect.left() + 14.0, rect.bottom() - 14.0),
                            egui::Align2::LEFT_CENTER,
                            sub,
                            egui::FontId::new(10.5, egui::FontFamily::Proportional),
                            p.text_muted,
                        );
                    }
                });
            });
    }

    fn render_top_dock(&mut self, ctx: &egui::Context, p: Palette) {
        egui::TopBottomPanel::top("hqx_top_dock")
            .frame(
                Frame::new()
                    .fill(p.bg_rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(12, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(semibold("hqxDPI", 15.0, p.text_primary));
                    ui.add_space(6.0);
                    let items = [
                        (ActiveTab::CommandDeck, "Komuta"),
                        (ActiveTab::Sites, "Siteler"),
                        (ActiveTab::IspDns, "İSS & DNS"),
                        (ActiveTab::SettingsService, "Ayarlar"),
                        (ActiveTab::About, "Hakkında"),
                    ];
                    for (tab, label) in items {
                        let sel = self.active_tab == tab;
                        let btn = egui::Button::new(semibold(
                            label,
                            11.8,
                            if sel { Color32::WHITE } else { p.text_secondary },
                        ))
                        .fill(if sel { p.emerald } else { p.bg_card_alt })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(btn).clicked() {
                            self.active_tab = tab;
                            if tab == ActiveTab::SettingsService {
                                self.spawn_service_refresh(ctx);
                            }
                        }
                    }
                });
            });
    }

    fn render_toast(&mut self, ui: &mut Ui, p: Palette) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        let (bg, fg) = if toast.is_error {
            (p.rose_soft, p.rose)
        } else {
            (p.emerald_soft, p.emerald)
        };
        Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.6)))
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if ui.small_button("×").clicked() {
                            self.toast = None;
                        }
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.add(egui::Label::new(semibold(&toast.text, 12.2, fg)).wrap());
                        });
                    });
                });
            });
        ui.add_space(10.0);
    }
}

// ============================================================================
// Tab 1: Komuta Merkezi (Pixel-Aligned 292px Equal-Height Bento Grid)
// ============================================================================

impl HqxDpiApp {
    fn render_tab_command_deck(&mut self, ui: &mut Ui, p: Palette, is_narrow: bool) {
        if let Some(old_path) = self.outdated_service_path.clone() {
            Frame::new()
                .fill(p.amber_soft)
                .stroke(Stroke::new(1.0_f32, p.amber))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(semibold("Klasör Taşındı:", 12.5, p.amber));
                        ui.label(regular(format!("Servis eski yolda ({old_path})."), 12.0, p.text_primary));
                        let btn = egui::Button::new(semibold("Servis Yolunu Güncelle", 11.8, Color32::WHITE))
                            .fill(p.amber)
                            .corner_radius(CornerRadius::same(8));
                        if ui.add_enabled(!self.service_busy, btn).clicked() {
                            let ctx = ui.ctx().clone();
                            self.handle_install_or_update_service(&ctx);
                        }
                    });
                });
            ui.add_space(12.0);
        }

        let active = self.is_protection_active();
        let service_mode = self.is_service_mode();
        let snap = self.current_stats();
        if active {
            self.sample_sparklines(&snap);
        }

        let cfg_snapshot = self.config.read().map(|c| c.clone()).unwrap_or_default();
        let filter_short = match cfg_snapshot.filter_mode {
            FilterMode::WhitelistOnly => "Sadece Seçili Siteler",
            FilterMode::AllExceptBlacklist => "Genel + Hariç Tutulanlar",
        };
        let dns_short = match cfg_snapshot.dns_mode {
            DnsMode::EncryptedDoH => match cfg_snapshot.doh_provider {
                DohProvider::Cloudflare => "Cloudflare DoH",
                DohProvider::Quad9 => "Quad9 DoH",
                DohProvider::Google => "Google DoH",
                DohProvider::AdGuard => "AdGuard DoH",
            },
            DnsMode::PortRedirect => "Port Yönlendirme",
            DnsMode::SystemDefault => "Sistem DNS",
        };

        let dpi_hist: Vec<u32> = self.spark_dpi.iter().copied().collect();
        let dns_hist: Vec<u32> = self.spark_dns.iter().copied().collect();
        let ac_hist: Vec<u32> = self.spark_ac.iter().copied().collect();

        let avail_w = ui.available_width().max(320.0);

        if is_narrow || avail_w < 640.0 {
            self.render_hero_orb_card(ui, avail_w, p, active, service_mode);
            ui.add_space(12.0);
            traffic_pipeline_card(
                ui,
                avail_w,
                active,
                cfg_snapshot.isp_profile.short_name(),
                dns_short,
                filter_short,
                cfg_snapshot.anti_cheat_shield_enabled,
                p,
            );
            ui.add_space(12.0);
            let tile_w = ((avail_w - 10.0) / 2.0).max(130.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                telemetry_spark_tile(ui, tile_w, 114.0, "Aşılan DPI", snap.sni_fragmented, "TLS SNI / HTTP", &dpi_hist, p.emerald, p);
                telemetry_spark_tile(ui, tile_w, 114.0, "Şifreli DNS", snap.dns_queries_protected, dns_short, &dns_hist, p.cyan, p);
                telemetry_spark_tile(ui, avail_w, 114.0, "Oyun & Banka Kalkanı", snap.anticheat_bypassed, "0 ms dokunulmaz", &ac_hist, p.indigo, p);
            });
        } else {
            // Flush Equal-Height 2-Column Bento Grid: Left 260x292 + Right (166 + 12 + 114 = 292)
            let left_w = 260.0;
            let right_w = (avail_w - left_w - 14.0).max(340.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;

                // Left Hero Power Core (exact 292px height)
                self.render_hero_orb_card(ui, left_w, p, active, service_mode);

                // Right Pipeline (166px) + 12px gap + 3 Sparkline Tiles (114px) = 292px flush!
                ui.vertical(|ui| {
                    traffic_pipeline_card(
                        ui,
                        right_w,
                        active,
                        cfg_snapshot.isp_profile.short_name(),
                        dns_short,
                        filter_short,
                        cfg_snapshot.anti_cheat_shield_enabled,
                        p,
                    );
                    ui.add_space(12.0);
                    let tile_w = ((right_w - 20.0) / 3.0).max(100.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        telemetry_spark_tile(ui, tile_w, 114.0, "Aşılan DPI", snap.sni_fragmented, "TLS SNI / HTTP", &dpi_hist, p.emerald, p);
                        telemetry_spark_tile(ui, tile_w, 114.0, "Şifreli DNS", snap.dns_queries_protected, dns_short, &dns_hist, p.cyan, p);
                        telemetry_spark_tile(ui, tile_w, 114.0, "Oyun Kalkanı", snap.anticheat_bypassed, "0 ms dokunulmaz", &ac_hist, p.indigo, p);
                    });
                });
            });
        }

        ui.add_space(14.0);

        // Sleek Collapsible Terminal Activity Drawer
        glass_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let toggle_label = if self.show_logs_drawer {
                    "▾  Canlı Etkinlik Günlüğü"
                } else {
                    "▸  Canlı Etkinlik Günlüğü"
                };
                if ui
                    .add(
                        egui::Button::new(semibold(toggle_label, 13.0, p.text_primary))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.show_logs_drawer = !self.show_logs_drawer;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.show_logs_drawer && !self.is_service_mode() {
                        let clr = egui::Button::new(regular("Temizle", 11.2, p.text_muted))
                            .fill(p.bg_card_alt)
                            .corner_radius(CornerRadius::same(7));
                        if ui.add(clr).clicked() {
                            self.stats.reset();
                        }
                    }
                    pill_badge(ui, &format!("{} olay", snap.logs.len()), p.text_muted, p.bg_card_alt);
                });
            });

            if self.show_logs_drawer {
                ui.add_space(8.0);
                Frame::new()
                    .fill(p.bg_input)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        if snap.logs.is_empty() {
                            ui.label(mono("Henüz ağ olayı kaydedilmedi. Korumayı başlattığınızda canlı akış burada görünür.", 11.3, p.text_muted));
                        } else {
                            ScrollArea::vertical()
                                .max_height(155.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    for entry in &snap.logs {
                                        let (tag, fg, bg) = match entry.kind {
                                            LogKind::DpiApplied => ("DPI", p.emerald, p.emerald_soft),
                                            LogKind::DnsProtected => ("DoH", p.cyan, p.cyan_soft),
                                            LogKind::AntiCheatBypass => ("KALKAN", p.indigo, p.indigo_soft),
                                            LogKind::Info => ("SİSTEM", p.text_muted, p.bg_card_alt),
                                            LogKind::Error => ("HATA", p.rose, p.rose_soft),
                                        };
                                        ui.horizontal_wrapped(|ui| {
                                            pill_badge(ui, tag, fg, bg);
                                            ui.label(mono(&entry.message, 11.3, p.text_secondary));
                                        });
                                        ui.add_space(3.0);
                                    }
                                });
                        }
                    });
            }
        });
    }

    fn render_hero_orb_card(
        &mut self,
        ui: &mut Ui,
        width: f32,
        p: Palette,
        active: bool,
        service_mode: bool,
    ) {
        ui.allocate_ui_with_layout(
            Vec2::new(width, 292.0),
            Layout::top_down(Align::Center),
            |ui| {
                glass_card(ui, p, |ui| {
                    ui.set_min_size(Vec2::new((width - 34.0).max(200.0), 258.0));
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        if quantum_shield_orb(ui, active, service_mode, p).clicked() {
                            let ctx = ui.ctx().clone();
                            self.toggle_protection(&ctx);
                        }
                        ui.add_space(10.0);

                        let (headline, accent) = if service_mode && active {
                            ("SERVİS KALKANI AKTİF", p.cyan)
                        } else if active {
                            ("KORUMA AKTİF", p.emerald)
                        } else {
                            ("HAZIR — BEKLEMEDE", p.text_muted)
                        };
                        ui.label(semibold(headline, 14.0, accent));
                        ui.add_space(10.0);

                        // Crisp labeled primary CTA pill button
                        let cta_label = if active { "KORUMAYI DURDUR" } else { "KORUMAYI BAŞLAT" };
                        let cta_fill = if active { p.rose_soft } else { p.emerald };
                        let cta_fg = if active { p.rose } else { Color32::WHITE };
                        let cta_stroke = if active {
                            Stroke::new(1.0_f32, p.rose.gamma_multiply(0.6))
                        } else {
                            Stroke::NONE
                        };
                        let cta = egui::Button::new(semibold(cta_label, 12.5, cta_fg))
                            .fill(cta_fill)
                            .stroke(cta_stroke)
                            .corner_radius(CornerRadius::same(10))
                            .min_size(Vec2::new((width - 56.0).clamp(160.0, 220.0), 36.0));
                        if ui.add(cta).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            let ctx = ui.ctx().clone();
                            self.toggle_protection(&ctx);
                        }

                        ui.add_space(10.0);
                        ui.label(mono("WinDivert 2.2 • 0.0 ms Oyun Etkisi", 10.0, p.text_muted));
                    });
                });
            },
        );
    }
}

// ============================================================================
// Tab 2: Site Kalkanı (Pro Data Table + Custom Vector Inputs)
// ============================================================================

impl HqxDpiApp {
    fn render_tab_sites(&mut self, ui: &mut Ui, p: Palette) {
        let mut config_changed = false;
        let current_mode = self
            .config
            .read()
            .map(|c| c.filter_mode)
            .unwrap_or(FilterMode::WhitelistOnly);

        if let Some(pick_whitelist) = segmented_two_way(
            ui,
            "Sadece Seçili Siteler (Whitelist — Önerilen)",
            "Genel Mod + Hariç Tutulanlar (Blacklist)",
            current_mode == FilterMode::WhitelistOnly,
            p,
        ) {
            let new_mode = if pick_whitelist {
                FilterMode::WhitelistOnly
            } else {
                FilterMode::AllExceptBlacklist
            };
            if new_mode != current_mode {
                if let Ok(mut cfg) = self.config.write() {
                    cfg.filter_mode = new_mode;
                }
                config_changed = true;
            }
        }

        ui.add_space(12.0);

        let active_mode = self
            .config
            .read()
            .map(|c| c.filter_mode)
            .unwrap_or(FilterMode::WhitelistOnly);

        if active_mode == FilterMode::WhitelistOnly {
            let packs: [(&str, &str, &[&str], Color32); 3] = [
                ("Discord Paketi", "Ses, sohbet ve CDN alan adları", PRESET_DISCORD_DOMAINS, p.indigo),
                ("Roblox Paketi", "Oyun istemcisi ve varlık sunucuları", PRESET_ROBLOX_DOMAINS, p.emerald),
                ("Sosyal & Araçlar", "Wattpad, Imgur, Pastebin, Goodreads", PRESET_SOCIAL_TOOLS_DOMAINS, p.cyan),
            ];

            if let Ok(mut cfg) = self.config.write() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                    let card_w = ((ui.available_width() - 20.0) / 3.0).clamp(190.0, 295.0);
                    for (title, desc, domains, accent) in packs {
                        let mut enabled = cfg.has_preset_pack(domains);
                        ui.allocate_ui(Vec2::new(card_w, 86.0), |ui| {
                            Frame::new()
                                .fill(if enabled { p.bg_card_alt } else { p.bg_card })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if enabled { accent.gamma_multiply(0.6) } else { p.border },
                                ))
                                .corner_radius(CornerRadius::same(14))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(semibold(title, 13.0, p.text_primary));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ios_switch(ui, &mut enabled, accent, p).changed() {
                                                cfg.toggle_preset_pack(domains, enabled);
                                                config_changed = true;
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);
                                    ui.label(regular(desc, 11.0, p.text_muted));
                                    ui.label(mono(format!("{} alan adı", domains.len()), 10.2, accent));
                                });
                        });
                    }
                });
            }
            ui.add_space(12.0);
        }

        // Pro Domain Table Card
        glass_card(ui, p, |ui| {
            let mut submit_add = false;
            let row_w = ui.available_width();
            ui.horizontal(|ui| {
                let input_w = (row_w - 100.0).max(160.0);
                let resp = pro_input_bar(
                    ui,
                    &mut self.new_domain_input,
                    "Alan adı veya tam link yapıştırın (örn: discord.com)",
                    input_w,
                    InputIcon::GlobePlus,
                    p,
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit_add = true;
                }
                let add_btn = egui::Button::new(semibold("+ Ekle", 12.5, Color32::WHITE))
                    .fill(p.emerald)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(88.0, 34.0));
                if ui.add(add_btn).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    submit_add = true;
                }
            });

            if submit_add {
                let raw = self.new_domain_input.trim().to_string();
                if !raw.is_empty() {
                    let added = self.config.write().ok().and_then(|mut cfg| match active_mode {
                        FilterMode::WhitelistOnly => cfg.add_to_whitelist(&raw),
                        FilterMode::AllExceptBlacklist => cfg.add_to_blacklist(&raw),
                    });
                    match added {
                        Some(clean) => {
                            self.new_domain_input.clear();
                            config_changed = true;
                            self.set_toast(false, format!("Listeye eklendi: {clean}"));
                        }
                        None => self.set_toast(true, "Geçerli bir alan adı girin (örn: discord.com)."),
                    }
                }
            }

            ui.add_space(8.0);
            let _ = pro_input_bar(
                ui,
                &mut self.domain_search,
                "Kayıtlı alan adlarında ara...",
                ui.available_width(),
                InputIcon::Search,
                p,
            );
            ui.add_space(10.0);

            // Structured Table Header
            Frame::new()
                .fill(p.bg_card_alt)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(semibold("ALAN ADI", 10.5, p.text_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(semibold("İŞLEM", 10.5, p.text_muted));
                            ui.add_space(46.0);
                            ui.label(semibold("KATEGORİ", 10.5, p.text_muted));
                        });
                    });
                });
            ui.add_space(4.0);

            let query = self.domain_search.trim().to_ascii_lowercase();
            let mut to_remove: Option<String> = None;

            let domains: Vec<String> = self
                .config
                .read()
                .map(|c| match active_mode {
                    FilterMode::WhitelistOnly => c.whitelist.clone(),
                    FilterMode::AllExceptBlacklist => c.blacklist.clone(),
                })
                .unwrap_or_default();

            let filtered: Vec<&String> = domains
                .iter()
                .filter(|d| query.is_empty() || d.to_ascii_lowercase().contains(&query))
                .collect();

            ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                if filtered.is_empty() {
                    ui.add_space(8.0);
                    ui.label(regular("Eşleşen alan adı bulunamadı.", 12.2, p.text_muted));
                } else {
                    for (idx, domain) in filtered.iter().enumerate() {
                        let (cat_label, cat_fg, cat_bg) = classify_domain(domain, p);
                        let row_bg = if idx % 2 == 0 { p.bg_input } else { Color32::TRANSPARENT };
                        Frame::new()
                            .fill(row_bg)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.0, p.emerald);
                                    ui.label(mono(*domain, 12.2, p.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let del = egui::Button::new(semibold("Kaldır", 11.0, p.rose))
                                            .fill(p.rose_soft)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6));
                                        if ui.add(del).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            to_remove = Some((*domain).clone());
                                        }
                                        ui.add_space(16.0);
                                        pill_badge(ui, cat_label, cat_fg, cat_bg);
                                    });
                                });
                            });
                    }
                }
            });

            if let Some(target) = to_remove {
                if let Ok(mut cfg) = self.config.write() {
                    match active_mode {
                        FilterMode::WhitelistOnly => cfg.whitelist.retain(|d| d != &target),
                        FilterMode::AllExceptBlacklist => cfg.blacklist.retain(|d| d != &target),
                    }
                    config_changed = true;
                }
            }
        });

        ui.add_space(12.0);

        glass_card(ui, p, |ui| {
            if let Ok(mut cfg) = self.config.write() {
                if setting_row_switch(
                    ui,
                    "Yerleşik Anti-Cheat & Banka Kalkanı",
                    "Vanguard (Valorant/LoL), VAC Live (CS2), BattlEye, e-Devlet ve Türk bankalarına hiçbir modda dokunulmaz.",
                    &mut cfg.anti_cheat_shield_enabled,
                    p.emerald,
                    p,
                ) {
                    config_changed = true;
                }
            }
            ui.add_space(6.0);
            let toggle_txt = if self.show_anticheat_list {
                "▾  Korunan alan adlarını gizle"
            } else {
                "▸  Korunan alan adlarını görüntüle"
            };
            if ui
                .add(
                    egui::Button::new(regular(toggle_txt, 11.8, p.cyan))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE),
                )
                .clicked()
            {
                self.show_anticheat_list = !self.show_anticheat_list;
            }
            if self.show_anticheat_list {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    for &d in PROTECTED_ANTICHEAT_AND_BANK_DOMAINS {
                        pill_badge(ui, d, p.text_muted, p.bg_card_alt);
                    }
                });
            }
        });

        if config_changed {
            let ctx = ui.ctx().clone();
            self.persist_and_notify_config(&ctx);
        }
    }
}

// ============================================================================
// Tab 3: İSS & Şifreli DNS
// ============================================================================

impl HqxDpiApp {
    fn render_tab_isp_dns(&mut self, ui: &mut Ui, p: Palette, ctx: &egui::Context) {
        let mut config_changed = false;

        glass_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                let btn = egui::Button::new(semibold(
                    if self.testing_profiles {
                        "Profiller Test Ediliyor..."
                    } else {
                        "Otomatik Analiz & En Uygun Profili Bul"
                    },
                    12.8,
                    Color32::WHITE,
                ))
                .fill(if self.testing_profiles { p.text_muted } else { p.cyan })
                .corner_radius(CornerRadius::same(10))
                .min_size(Vec2::new(260.0, 36.0));

                if ui.add_enabled(!self.testing_profiles, btn).clicked() {
                    self.start_auto_profile_test(ctx);
                }

                if self.testing_profiles {
                    ui.spinner();
                    let msg = self
                        .profile_test_progress
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_else(|_| "Test ediliyor...".to_string());
                    ui.label(regular(msg, 12.0, p.text_secondary));
                }
            });

            if !self.profile_test_results.is_empty() {
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    for res in &self.profile_test_results {
                        let (fg, bg, txt) = if res.success {
                            let ms = res
                                .latency_ms
                                .map(|m| format!("{m} ms"))
                                .unwrap_or_else(|| "OK".to_string());
                            (p.emerald, p.emerald_soft, format!("{} • {ms}", res.profile.short_name()))
                        } else {
                            (p.rose, p.rose_soft, format!("{} • Başarısız", res.profile.short_name()))
                        };
                        pill_badge(ui, &txt, fg, bg);
                    }
                });
            }
        });

        ui.add_space(12.0);

        let profiles = [
            (IspProfile::GeneralTurkey, "TTL 4 • SNI Split • Bad-CSUM"),
            (IspProfile::SuperonlineMode1, "TTL 3 • Fiber Mod 1 • Ters Frag"),
            (IspProfile::SuperonlineMode2, "TTL 3 • 1-Byte Agresif • Ters Frag"),
            (IspProfile::KablonetVodafone, "TTL 5 • SNI Split • Ters Frag"),
            (IspProfile::Custom, "Özel Gelişmiş Parametreler"),
        ];

        if let Ok(mut cfg) = self.config.write() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                let avail = ui.available_width();
                let card_w = if avail >= 560.0 { (avail - 10.0) * 0.5 } else { avail };

                for (prof, tags) in profiles {
                    let selected = cfg.isp_profile == prof;
                    ui.allocate_ui(Vec2::new(card_w, 92.0), |ui| {
                        let resp = Frame::new()
                            .fill(if selected { p.emerald_soft } else { p.bg_card })
                            .stroke(Stroke::new(
                                if selected { 1.4_f32 } else { 1.0_f32 },
                                if selected { p.emerald } else { p.border },
                            ))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(13))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(semibold(
                                        prof.short_name(),
                                        13.2,
                                        if selected { p.emerald } else { p.text_primary },
                                    ));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if selected {
                                            pill_badge(ui, "SEÇİLİ", p.emerald, p.emerald_soft);
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                                ui.label(regular(prof.description(), 11.2, p.text_muted));
                                ui.add_space(4.0);
                                ui.label(mono(tags, 10.2, if selected { p.emerald } else { p.cyan }));
                            })
                            .response;

                        if resp
                            .interact(Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                            && cfg.isp_profile != prof
                        {
                            cfg.isp_profile = prof;
                            config_changed = true;
                        }
                    });
                }
            });
        }

        ui.add_space(12.0);

        glass_card(ui, p, |ui| {
            ui.label(semibold("DNS Güvenlik Katmanı", 13.8, p.text_primary));
            ui.add_space(8.0);

            if let Ok(mut cfg) = self.config.write() {
                ui.horizontal_wrapped(|ui| {
                    for (mode, label) in [
                        (DnsMode::EncryptedDoH, "Şifreli DNS (DoH)"),
                        (DnsMode::PortRedirect, "Hızlı Port Yönlendirme"),
                        (DnsMode::SystemDefault, "Sistem Varsayılanı"),
                    ] {
                        let sel = cfg.dns_mode == mode;
                        let btn = egui::Button::new(semibold(
                            label,
                            12.2,
                            if sel { Color32::WHITE } else { p.text_secondary },
                        ))
                        .fill(if sel { p.cyan } else { p.bg_card_alt })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(9))
                        .min_size(Vec2::new(152.0, 34.0));
                        if ui.add(btn).clicked() && cfg.dns_mode != mode {
                            cfg.dns_mode = mode;
                            config_changed = true;
                        }
                    }
                });

                ui.add_space(10.0);

                match cfg.dns_mode {
                    DnsMode::EncryptedDoH => {
                        ui.label(regular("Şifreli DoH Sağlayıcısı (Port 443 HTTPS):", 11.8, p.text_muted));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for prov in [
                                DohProvider::Cloudflare,
                                DohProvider::Quad9,
                                DohProvider::Google,
                                DohProvider::AdGuard,
                            ] {
                                let sel = cfg.doh_provider == prov;
                                let btn = egui::Button::new(semibold(
                                    prov.display_name(),
                                    11.6,
                                    if sel { p.emerald } else { p.text_secondary },
                                ))
                                .fill(if sel { p.emerald_soft } else { p.bg_input })
                                .stroke(Stroke::new(1.0_f32, if sel { p.emerald } else { p.border }))
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(btn).clicked() && cfg.doh_provider != prov {
                                    cfg.doh_provider = prov;
                                    config_changed = true;
                                }
                            }
                        });
                    }
                    DnsMode::PortRedirect => {
                        ui.label(regular("Alternatif Port DNS Sunucusu:", 11.8, p.text_muted));
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for prov in [
                                PortRedirectProvider::AdGuard5353,
                                PortRedirectProvider::OpenDns443,
                                PortRedirectProvider::Yandex1253,
                            ] {
                                let sel = cfg.port_redirect_provider == prov;
                                let btn = egui::Button::new(semibold(
                                    prov.display_name(),
                                    11.6,
                                    if sel { p.emerald } else { p.text_secondary },
                                ))
                                .fill(if sel { p.emerald_soft } else { p.bg_input })
                                .stroke(Stroke::new(1.0_f32, if sel { p.emerald } else { p.border }))
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(btn).clicked() && cfg.port_redirect_provider != prov {
                                    cfg.port_redirect_provider = prov;
                                    config_changed = true;
                                }
                            }
                        });
                    }
                    DnsMode::SystemDefault => {
                        ui.label(regular(
                            "Windows ağ bağdaştırıcınızda tanımlı olan mevcut DNS ayarları korunur.",
                            11.8,
                            p.text_muted,
                        ));
                    }
                }
            }
        });

        ui.add_space(12.0);

        glass_card(ui, p, |ui| {
            let hdr = if self.show_advanced_dpi {
                "▾  Gelişmiş Paket Mühendisliği (İsteğe Bağlı)"
            } else {
                "▸  Gelişmiş Paket Mühendisliği (İsteğe Bağlı)"
            };
            if ui
                .add(
                    egui::Button::new(semibold(hdr, 13.2, p.text_primary))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE),
                )
                .clicked()
            {
                self.show_advanced_dpi = !self.show_advanced_dpi;
            }

            if self.show_advanced_dpi {
                ui.add_space(10.0);
                if let Ok(mut cfg) = self.config.write() {
                    let mut edited = false;
                    let params: &mut CustomDpiParams = &mut cfg.custom_params;

                    ui.horizontal(|ui| {
                        ui.label(regular("Sahte Paket TTL (1–15):", 12.2, p.text_secondary));
                        if ui.add(egui::Slider::new(&mut params.fake_ttl, 1..=15)).changed() {
                            edited = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(regular("Parçalama Pozisyonu (byte):", 12.2, p.text_secondary));
                        if ui.add(egui::Slider::new(&mut params.split_pos, 1..=64)).changed() {
                            edited = true;
                        }
                    });
                    ui.add_space(8.0);

                    if setting_row_switch(ui, "SNI Alan Adı Ortadan Parçalama", "TLS ClientHello paketini doğrudan alan adının içinden böler.", &mut params.split_at_sni, p.emerald, p) {
                        edited = true;
                    }
                    ui.add_space(6.0);
                    if setting_row_switch(ui, "Ters Segmentasyon (Reverse Frag)", "İkinci TCP parçasını önce göndererek DPI birleştiricilerini şaşırtır.", &mut params.reverse_frag, p.emerald, p) {
                        edited = true;
                    }
                    ui.add_space(6.0);
                    if setting_row_switch(ui, "Sahte Paket Enjeksiyonu", "Düşük TTL ile DPI kutusunu yanıltan sahte ön paket gönderir.", &mut params.fake_packet_enabled, p.emerald, p) {
                        edited = true;
                    }
                    ui.add_space(6.0);
                    if setting_row_switch(ui, "Hatalı TCP Checksum (Önerilen)", "Sahte paketin gerçek sunucular tarafından sessizce düşürülmesini sağlar.", &mut params.fake_bad_checksum, p.cyan, p) {
                        edited = true;
                    }
                    ui.add_space(6.0);
                    if setting_row_switch(ui, "HTTP Host Karma Harf", "Düz HTTP başlıklarını hOsT: biçiminde iletir.", &mut params.http_host_mix_case, p.cyan, p) {
                        edited = true;
                    }
                    ui.add_space(6.0);
                    if setting_row_switch(ui, "Hedeflerde QUIC (UDP/443) Fallback", "Yalnızca listedeki hedeflerde tarayıcıyı anında TCP TLS'e geçirir.", &mut params.block_quic_on_targets, p.indigo, p) {
                        edited = true;
                    }

                    if edited {
                        cfg.isp_profile = IspProfile::Custom;
                        config_changed = true;
                    }
                }
            }
        });

        if config_changed {
            let ctx = ui.ctx().clone();
            self.persist_and_notify_config(&ctx);
        }
    }
}

// ============================================================================
// Tab 4: Sistem & Servis
// ============================================================================

impl HqxDpiApp {
    fn render_tab_settings_service(&mut self, ui: &mut Ui, p: Palette) {
        let mut config_changed = false;
        let mut startup_req: Option<bool> = None;

        glass_card(ui, p, |ui| {
            if let Ok(mut cfg) = self.config.write() {
                if setting_row_switch(
                    ui,
                    "Çarpıya (×) basınca sistem tepsisine küçült",
                    "Spotify tarzı arka plan kullanımı (tepside %0.0 CPU). Kapalıyken (varsayılan) kapatma tuşu sürücüyü temizleyip tamamen çıkar.",
                    &mut cfg.minimize_to_tray_on_close,
                    p.emerald,
                    p,
                ) {
                    config_changed = true;
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                let mut startup_on = cfg.run_at_startup;
                if setting_row_switch(
                    ui,
                    "Windows başlangıcında otomatik başlat",
                    "Yönetici onayı (UAC) sormadan sistem tepsisinde küçük açılır ve son yapılan ayarla devam eder.",
                    &mut startup_on,
                    p.cyan,
                    p,
                ) {
                    startup_req = Some(startup_on);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);

                if setting_row_switch(
                    ui,
                    "Koyu (Cyber-Glass) Tema",
                    "Windows 11 başlık çubuğuyla tam uyumlu koyu veya aydınlık görünüm.",
                    &mut cfg.dark_mode,
                    p.indigo,
                    p,
                ) {
                    config_changed = true;
                }
            }
        });

        if let Some(enable) = startup_req {
            if !self.startup_busy {
                self.startup_busy = true;
                let tx = self.bg_tx.clone();
                let wake_ctx = ui.ctx().clone();
                std::thread::Builder::new()
                    .name("hqxDPI-startup-op".to_string())
                    .spawn(move || {
                        let result = set_startup_enabled(enable);
                        let _ = tx.send(BgTaskMsg::StartupOpFinished {
                            enabled: enable,
                            result,
                        });
                        wake_ctx.request_repaint();
                    })
                    .ok();
            }
        }

        if config_changed {
            let ctx = ui.ctx().clone();
            self.persist_and_notify_config(&ctx);
        }

        ui.add_space(14.0);

        glass_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(semibold("Arka Plan Windows Servisi", 14.0, p.text_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ref_btn = egui::Button::new(regular("Yenile", 11.5, p.text_secondary))
                        .fill(p.bg_card_alt)
                        .corner_radius(CornerRadius::same(7));
                    if ui.add_enabled(!self.service_busy, ref_btn).clicked() {
                        let ctx = ui.ctx().clone();
                        self.spawn_service_refresh(&ctx);
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(regular(
                "Hiçbir .bat dosyası gerekmeden hqxDPI'yı kalıcı Windows servisi olarak kurabilir veya tek tıkla kaldırabilirsiniz.",
                11.8,
                p.text_muted,
            ));
            ui.add_space(10.0);

            let (st_txt, st_fg, st_bg) = match self.service_state {
                ServiceState::Running => ("● Servis Çalışıyor", p.emerald, p.emerald_soft),
                ServiceState::Stopped => ("● Kurulu (Durduruldu)", p.amber, p.amber_soft),
                ServiceState::NotInstalled => ("● Kurulu Değil", p.text_muted, p.bg_card_alt),
                ServiceState::Unknown => ("● Durum Bilinmiyor", p.cyan, p.cyan_soft),
            };
            ui.horizontal_wrapped(|ui| {
                pill_badge(ui, st_txt, st_fg, st_bg);
                if self.service_busy {
                    pill_badge(ui, self.service_busy_text, p.cyan, p.cyan_soft);
                }
            });

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                let install_btn =
                    egui::Button::new(semibold("Servis Olarak Kur & Başlat", 12.5, Color32::WHITE))
                        .fill(p.emerald)
                        .corner_radius(CornerRadius::same(9))
                        .min_size(Vec2::new(205.0, 38.0));
                if ui.add_enabled(!self.service_busy, install_btn).clicked() {
                    let ctx = ui.ctx().clone();
                    self.handle_install_or_update_service(&ctx);
                }

                let remove_btn = egui::Button::new(semibold("Servisi Durdur & Kaldır", 12.5, p.rose))
                    .fill(p.rose_soft)
                    .stroke(Stroke::new(1.0_f32, p.rose.gamma_multiply(0.55)))
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(195.0, 38.0));
                if ui
                    .add_enabled(
                        !self.service_busy && self.service_state != ServiceState::NotInstalled,
                        remove_btn,
                    )
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.handle_remove_service(&ctx);
                }
            });
        });
    }
}

// ============================================================================
// Tab 5: Hakkında & Lisanslar
// ============================================================================

impl HqxDpiApp {
    fn render_tab_about(&mut self, ui: &mut Ui, p: Palette) {
        glass_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(semibold(format!("hqxDPI v{APP_VERSION}"), 15.5, p.text_primary));
                pill_badge(ui, "hqx (hqxDPI)", p.emerald, p.emerald_soft);
                pill_badge(ui, "Apache 2.0", p.cyan, p.cyan_soft);
            });
            ui.add_space(6.0);
            ui.label(regular(
                "Windows için Rust ile sıfırdan geliştirilmiş, düşük kaynak tüketimli cerrahi DPI aşma ve şifreli DNS (DoH) uygulaması.",
                12.2,
                p.text_secondary,
            ));
            ui.add_space(10.0);

            let open_btn = egui::Button::new(semibold("Uygulama Klasörünü Aç", 12.2, p.text_primary))
                .fill(p.bg_card_alt)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(9))
                .min_size(Vec2::new(180.0, 34.0));
            if ui.add(open_btn).clicked() {
                let _ = std::process::Command::new("explorer").arg(exe_dir()).spawn();
            }
        });

        ui.add_space(12.0);

        glass_card(ui, p, |ui| {
            if let Some(pick_hqx) = segmented_two_way(
                ui,
                "hqxDPI Lisansı (Apache 2.0)",
                "WinDivert 2.2 Bildirimi (LGPL v3.0)",
                self.license_view == LicenseView::HqxDpi,
                p,
            ) {
                self.license_view = if pick_hqx {
                    LicenseView::HqxDpi
                } else {
                    LicenseView::WinDivert
                };
            }
            ui.add_space(10.0);

            let text = match self.license_view {
                LicenseView::HqxDpi => &self.license_hqxdpi_text,
                LicenseView::WinDivert => &self.license_windivert_text,
            };

            Frame::new()
                .fill(p.bg_input)
                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.add(egui::Label::new(mono(text, 11.0, p.text_muted)).wrap());
                    });
                });
        });
    }
}

fn push_spark(buf: &mut VecDeque<u32>, v: u32) {
    if buf.len() >= SPARK_LEN {
        buf.pop_front();
    }
    buf.push_back(v);
}

fn classify_domain(domain: &str, p: Palette) -> (&'static str, Color32, Color32) {
    if PRESET_DISCORD_DOMAINS.iter().any(|&d| domain.eq_ignore_ascii_case(d)) {
        ("Discord", p.indigo, p.indigo_soft)
    } else if PRESET_ROBLOX_DOMAINS.iter().any(|&d| domain.eq_ignore_ascii_case(d)) {
        ("Roblox", p.emerald, p.emerald_soft)
    } else if PRESET_SOCIAL_TOOLS_DOMAINS.iter().any(|&d| domain.eq_ignore_ascii_case(d)) {
        ("Sosyal", p.cyan, p.cyan_soft)
    } else {
        ("Özel", p.text_muted, p.bg_card_alt)
    }
}

fn load_license_file(filename: &str, fallback: &str) -> String {
    let path = exe_dir().join("licenses").join(filename);
    std::fs::read_to_string(&path).unwrap_or_else(|_| fallback.to_string())
}

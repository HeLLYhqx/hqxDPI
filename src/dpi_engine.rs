use crate::config::{decide_domain, AppConfig, DnsMode, DpiDecision, EngineStats, LogKind};
use crate::dns_handler::{DnsHandler, TargetIpSet};
use crate::packet_parser::{
    build_fake_tcp_packet, build_split_tcp_packets, corrupt_tcp_checksum, extract_http_host,
    extract_tls_sni, mix_http_host_case, parse_ip_header, parse_tcp_bounds, parse_udp_bounds,
};
use crate::windivert_ffi::{
    unload_windivert_driver, WinDivertAddress, WinDivertLib, WINDIVERT_LAYER_NETWORK,
    WINDIVERT_SHUTDOWN_BOTH,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};

pub struct DpiEngine {
    config: Arc<RwLock<AppConfig>>,
    stats: Arc<EngineStats>,
    running: Arc<AtomicBool>,
    shared_handle: Arc<AtomicUsize>,
    lib: Option<Arc<WinDivertLib>>,
    worker: Option<JoinHandle<()>>,
    active_filter: String,
}

impl DpiEngine {
    pub fn new(config: Arc<RwLock<AppConfig>>, stats: Arc<EngineStats>) -> Self {
        Self {
            config,
            stats,
            running: Arc::new(AtomicBool::new(false)),
            shared_handle: Arc::new(AtomicUsize::new(0)),
            lib: None,
            worker: None,
            active_filter: String::new(),
        }
    }

    /// Builds a surgical WinDivert filter string that NEVER captures game UDP ports.
    pub fn build_filter_string(cfg: &AppConfig) -> String {
        let mut filter = String::from(
            "(outbound and !loopback and ((tcp.DstPort == 443 and tcp.PayloadLength > 0) or (tcp.DstPort == 80 and tcp.PayloadLength > 0)))",
        );

        match cfg.dns_mode {
            DnsMode::EncryptedDoH => {
                filter.push_str(" or (outbound and !loopback and udp.DstPort == 53)");
            }
            DnsMode::PortRedirect => {
                let redir_port = cfg.port_redirect_provider.port();
                filter.push_str(&format!(
                    " or (outbound and !loopback and udp.DstPort == 53) or (inbound and !loopback and udp.SrcPort == {redir_port})"
                ));
            }
            DnsMode::SystemDefault => {}
        }

        if cfg.effective_dpi_params().block_quic_on_targets {
            filter.push_str(" or (outbound and !loopback and udp.DstPort == 443)");
        }

        filter
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.is_running() {
            return Ok(());
        }

        let lib = match &self.lib {
            Some(existing) => Arc::clone(existing),
            None => {
                let loaded = Arc::new(WinDivertLib::load()?);
                self.lib = Some(Arc::clone(&loaded));
                loaded
            }
        };

        let filter = {
            let cfg = self
                .config
                .read()
                .map_err(|_| "Yapılandırma okunamadı.".to_string())?;
            Self::build_filter_string(&cfg)
        };

        lib.compile_filter(&filter, WINDIVERT_LAYER_NETWORK)?;

        let raw_handle = lib.open(&filter, WINDIVERT_LAYER_NETWORK, 0, 0)?;
        let handle_usize = raw_handle as usize;

        self.shared_handle.store(handle_usize, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        self.active_filter = filter;

        let w_lib = Arc::clone(&lib);
        let w_cfg = Arc::clone(&self.config);
        let w_stats = Arc::clone(&self.stats);
        let w_running = Arc::clone(&self.running);

        let worker = thread::Builder::new()
            .name("hqxDPI-engine".to_string())
            .spawn(move || {
                packet_loop(w_lib, handle_usize, w_cfg, w_stats, w_running);
            })
            .map_err(|e| format!("DPI motor iş parçacığı başlatılamadı: {e}"))?;

        self.worker = Some(worker);
        self.stats
            .push_log(LogKind::Info, "hqxDPI koruma motoru başlatıldı.");
        Ok(())
    }

    pub fn stop(&mut self) {
        if !self.is_running() && self.worker.is_none() {
            return;
        }

        self.running.store(false, Ordering::SeqCst);
        let handle_usize = self.shared_handle.load(Ordering::SeqCst);

        if let Some(lib) = &self.lib {
            if handle_usize != 0 {
                lib.shutdown(handle_usize as *mut c_void, WINDIVERT_SHUTDOWN_BOTH);
            }
        }

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }

        let handle_to_close = self.shared_handle.swap(0, Ordering::SeqCst);
        if let Some(lib) = &self.lib {
            if handle_to_close != 0 {
                lib.close(handle_to_close as *mut c_void);
            }
        }

        unload_windivert_driver();
        self.active_filter.clear();
        self.stats.push_log(
            LogKind::Info,
            "hqxDPI koruma motoru durduruldu ve sürücü RAM'den kaldırıldı.",
        );
    }

    /// Restarts the engine ONLY if the compiled WinDivert filter string changed;
    /// otherwise live `RwLock<AppConfig>` changes apply immediately on the next packet.
    pub fn notify_config_changed(&mut self) {
        if !self.is_running() {
            return;
        }

        let new_filter = match self.config.read() {
            Ok(cfg) => Self::build_filter_string(&cfg),
            Err(_) => return,
        };

        if new_filter != self.active_filter {
            self.stats.push_log(
                LogKind::Info,
                "Filtre değişikliği algılandı, motor yeniden başlatılıyor...",
            );
            self.stop();
            if let Err(err) = self.start() {
                self.stats.push_log(
                    LogKind::Error,
                    format!("Motor yeniden başlatılamadı: {err}"),
                );
            }
        }
    }
}

impl Drop for DpiEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn packet_loop(
    lib: Arc<WinDivertLib>,
    handle_usize: usize,
    config: Arc<RwLock<AppConfig>>,
    stats: Arc<EngineStats>,
    running: Arc<AtomicBool>,
) {
    let handle = handle_usize as *mut c_void;
    let target_ips = Arc::new(TargetIpSet::new());
    let mut dns_handler = DnsHandler::new(
        Arc::clone(&lib),
        handle_usize,
        Arc::clone(&config),
        Arc::clone(&stats),
        Arc::clone(&target_ips),
    );

    let mut buf = vec![0u8; 65535];
    let mut addr = WinDivertAddress::new_zeroed();

    while running.load(Ordering::Relaxed) {
        let len = match lib.recv(handle, &mut buf, &mut addr) {
            Ok(n) if n > 0 => n,
            Ok(_) => continue,
            Err(err) => {
                // ERROR_NO_DATA (232), ERROR_INVALID_HANDLE (6), ERROR_OPERATION_ABORTED (995)
                if !running.load(Ordering::Relaxed) || err == 232 || err == 6 || err == 995 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            }
        };

        stats.packets_inspected.fetch_add(1, Ordering::Relaxed);
        let pkt = &mut buf[..len];

        let Some(ip) = parse_ip_header(pkt) else {
            let _ = lib.send(handle, pkt, &addr);
            continue;
        };

        // 1) Handle UDP packets (DNS + targeted QUIC drop)
        if let Some((_, _, src_port, dst_port)) = parse_udp_bounds(pkt, &ip) {
            if addr.is_outbound() && dst_port == 53 {
                if dns_handler.handle_outbound_dns(pkt, &addr) {
                    continue;
                }
                let _ = lib.send(handle, pkt, &addr);
                continue;
            }

            if !addr.is_outbound() {
                let is_redir = config
                    .read()
                    .map(|c| {
                        c.dns_mode == DnsMode::PortRedirect
                            && src_port == c.port_redirect_provider.port()
                    })
                    .unwrap_or(false);
                if is_redir && dns_handler.handle_inbound_redirect_dns(pkt, &mut addr) {
                    continue;
                }
                let _ = lib.send(handle, pkt, &addr);
                continue;
            }

            if addr.is_outbound() && dst_port == 443 {
                let block_quic = config
                    .read()
                    .map(|c| c.effective_dpi_params().block_quic_on_targets)
                    .unwrap_or(false);
                if block_quic && target_ips.contains(&ip.dst_ip()) {
                    // Drop QUIC ONLY for DPI-targeted domains so traffic falls back to TCP TLS
                    continue;
                }
                let _ = lib.send(handle, pkt, &addr);
                continue;
            }

            let _ = lib.send(handle, pkt, &addr);
            continue;
        }

        // 2) Handle outbound TCP 443 (TLS ClientHello) and TCP 80 (HTTP)
        if addr.is_outbound() {
            if let Some((_, payload_offset, _, dst_port, _)) = parse_tcp_bounds(pkt, &ip) {
                let pkt_end = ip.packet_end().min(pkt.len());
                if payload_offset < pkt_end {
                    let payload = &pkt[payload_offset..pkt_end];

                    if dst_port == 443 {
                        if let Some((sni, sni_offset)) = extract_tls_sni(payload) {
                            let (decision, params) = match config.read() {
                                Ok(cfg) => {
                                    (decide_domain(&sni, &cfg), cfg.effective_dpi_params())
                                }
                                Err(_) => {
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                            };

                            match decision {
                                DpiDecision::BypassAntiCheatShield => {
                                    stats.anticheat_bypassed.fetch_add(1, Ordering::Relaxed);
                                    stats.push_log(
                                        LogKind::AntiCheatBypass,
                                        format!("Kalkan korudu (dokunulmadı): {sni}"),
                                    );
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                                DpiDecision::BypassFilter => {
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                                DpiDecision::ApplyDpi => {
                                    target_ips.insert_ips(&[ip.dst_ip()]);

                                    let payload_len = payload.len();
                                    let split_pos = if params.split_at_sni {
                                        let mid = sni_offset + (sni.len() / 2).max(1);
                                        mid.clamp(1, payload_len.saturating_sub(1))
                                    } else {
                                        params.split_pos.clamp(1, payload_len.saturating_sub(1))
                                    };

                                    // Optional fake TLS decoy packet
                                    if params.fake_packet_enabled {
                                        if let Some(mut fake_pkt) =
                                            build_fake_tcp_packet(pkt, params.fake_ttl)
                                        {
                                            let mut fake_addr = addr;
                                            fake_addr.clear_checksum_flags();
                                            lib.calc_checksums(&mut fake_pkt, &mut fake_addr, 0);
                                            if params.fake_bad_checksum {
                                                corrupt_tcp_checksum(&mut fake_pkt);
                                                fake_addr.clear_tcp_checksum_flag();
                                            }
                                            let _ = lib.send(handle, &fake_pkt, &fake_addr);
                                        }
                                    }

                                    // Split original ClientHello into 2 TCP segments
                                    if let Some((mut seg1, mut seg2)) =
                                        build_split_tcp_packets(pkt, split_pos)
                                    {
                                        let mut a1 = addr;
                                        a1.clear_checksum_flags();
                                        lib.calc_checksums(&mut seg1, &mut a1, 0);

                                        let mut a2 = addr;
                                        a2.clear_checksum_flags();
                                        lib.calc_checksums(&mut seg2, &mut a2, 0);

                                        if params.reverse_frag {
                                            let _ = lib.send(handle, &seg2, &a2);
                                            let _ = lib.send(handle, &seg1, &a1);
                                        } else {
                                            let _ = lib.send(handle, &seg1, &a1);
                                            let _ = lib.send(handle, &seg2, &a2);
                                        }

                                        stats.sni_fragmented.fetch_add(1, Ordering::Relaxed);
                                        stats.push_log(
                                            LogKind::DpiApplied,
                                            format!("TLS SNI parçalandı: {sni}"),
                                        );
                                        continue;
                                    }
                                }
                            }
                        }
                    } else if dst_port == 80 {
                        if let Some((host, host_offset)) = extract_http_host(payload) {
                            let (decision, params) = match config.read() {
                                Ok(cfg) => {
                                    (decide_domain(&host, &cfg), cfg.effective_dpi_params())
                                }
                                Err(_) => {
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                            };

                            match decision {
                                DpiDecision::BypassAntiCheatShield => {
                                    stats.anticheat_bypassed.fetch_add(1, Ordering::Relaxed);
                                    stats.push_log(
                                        LogKind::AntiCheatBypass,
                                        format!("Kalkan korudu (HTTP): {host}"),
                                    );
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                                DpiDecision::BypassFilter => {
                                    let _ = lib.send(handle, pkt, &addr);
                                    continue;
                                }
                                DpiDecision::ApplyDpi => {
                                    if params.http_host_mix_case {
                                        mix_http_host_case(pkt, host_offset);
                                    }
                                    let payload_len = pkt_end.saturating_sub(payload_offset);
                                    let split_pos = (host_offset + 2)
                                        .clamp(1, payload_len.saturating_sub(1));

                                    if let Some((mut seg1, mut seg2)) =
                                        build_split_tcp_packets(pkt, split_pos)
                                    {
                                        let mut a1 = addr;
                                        a1.clear_checksum_flags();
                                        lib.calc_checksums(&mut seg1, &mut a1, 0);

                                        let mut a2 = addr;
                                        a2.clear_checksum_flags();
                                        lib.calc_checksums(&mut seg2, &mut a2, 0);

                                        if params.reverse_frag {
                                            let _ = lib.send(handle, &seg2, &a2);
                                            let _ = lib.send(handle, &seg1, &a1);
                                        } else {
                                            let _ = lib.send(handle, &seg1, &a1);
                                            let _ = lib.send(handle, &seg2, &a2);
                                        }

                                        stats.sni_fragmented.fetch_add(1, Ordering::Relaxed);
                                        stats.push_log(
                                            LogKind::DpiApplied,
                                            format!("HTTP Host parçalandı: {host}"),
                                        );
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Default: pass through unmodified
        let _ = lib.send(handle, pkt, &addr);
    }

    dns_handler.shutdown();
}

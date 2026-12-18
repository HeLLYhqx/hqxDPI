use crate::config::{should_apply_dpi, AppConfig, DnsMode, DohProvider, EngineStats, LogKind};
use crate::packet_parser::{
    extract_dns_answer_ips, parse_dns_qname, parse_ip_header, parse_udp_bounds, IpHeaderInfo,
};
use crate::windivert_ffi::{WinDivertAddress, WinDivertLib};
use std::collections::HashMap;
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

const TARGET_IP_TTL: Duration = Duration::from_secs(600);
const DNS_CACHE_TTL: Duration = Duration::from_secs(120);
const NAT_ENTRY_TTL: Duration = Duration::from_secs(30);
const DOH_WORKER_COUNT: usize = 4;
const DOH_CHANNEL_CAP: usize = 128;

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

/// Builds a standard RFC 1035 DNS A-record query packet for `domain`.
pub fn build_dns_query_packet(domain: &str, tx_id: u16) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&tx_id.to_be_bytes()); // Transaction ID
    buf.extend_from_slice(&0x0100u16.to_be_bytes()); // Flags: Standard query, RD=1
    buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT = 1
    buf.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    buf.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT = 0

    for label in domain.trim_matches('.').split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            continue;
        }
        buf.push(bytes.len() as u8);
        buf.extend_from_slice(bytes);
    }
    buf.push(0x00); // Root label
    buf.extend_from_slice(&1u16.to_be_bytes()); // QTYPE = A
    buf.extend_from_slice(&1u16.to_be_bytes()); // QCLASS = IN
    buf
}

/// Sends a DNS-over-HTTPS (RFC 8484) `POST /dns-query` request directly to `provider.host_ip():443`
/// using Windows native WinHTTP (zero TLS crate dependencies).
pub fn doh_query_winhttp(
    provider: DohProvider,
    wire_query: &[u8],
    timeout_ms: i32,
) -> Result<Vec<u8>, String> {
    if wire_query.len() < 12 {
        return Err("Geçersiz DNS sorgu paketi.".to_string());
    }

    let ua = to_wide_null("hqxDPI/1.0");
    let host = to_wide_null(provider.host_ip());
    let method = to_wide_null("POST");
    let path = to_wide_null(provider.path());
    let headers = to_wide_null(
        "Content-Type: application/dns-message\r\nAccept: application/dns-message\r\n",
    );

    let h_session = WinHttpHandle::new(unsafe {
        WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    })
    .ok_or_else(|| format!("WinHttpOpen başarısız (kod {})", unsafe { GetLastError() }))?;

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
        WinHttpHandle::new(unsafe { WinHttpConnect(h_session.as_raw(), host.as_ptr(), 443, 0) })
            .ok_or_else(|| {
                format!("WinHttpConnect başarısız (kod {})", unsafe { GetLastError() })
            })?;

    let h_request = WinHttpHandle::new(unsafe {
        WinHttpOpenRequest(
            h_connect.as_raw(),
            method.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })
    .ok_or_else(|| {
        format!("WinHttpOpenRequest başarısız (kod {})", unsafe {
            GetLastError()
        })
    })?;

    let hdr_len = (headers.len().saturating_sub(1)) as u32;
    let body_len = wire_query.len() as u32;
    let sent = unsafe {
        WinHttpSendRequest(
            h_request.as_raw(),
            headers.as_ptr(),
            hdr_len,
            wire_query.as_ptr() as *const c_void,
            body_len,
            body_len,
            0,
        )
    };
    if sent == 0 {
        return Err(format!("WinHttpSendRequest başarısız (kod {})", unsafe {
            GetLastError()
        }));
    }

    let received = unsafe { WinHttpReceiveResponse(h_request.as_raw(), std::ptr::null_mut()) };
    if received == 0 {
        return Err(format!(
            "WinHttpReceiveResponse başarısız (kod {})",
            unsafe { GetLastError() }
        ));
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
    if ok_status == 0 || status_code != 200 {
        return Err(format!("DoH sunucusu HTTP {status_code} döndürdü."));
    }

    let mut response = Vec::with_capacity(512);
    const MAX_DNS_RESP: usize = 65536;
    loop {
        let mut avail: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(h_request.as_raw(), &mut avail) } == 0 {
            break;
        }
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(MAX_DNS_RESP.saturating_sub(response.len()));
        if to_read == 0 {
            break;
        }
        let start = response.len();
        response.resize(start + to_read, 0);
        let mut read: u32 = 0;
        let ok = unsafe {
            WinHttpReadData(
                h_request.as_raw(),
                response[start..].as_mut_ptr() as *mut c_void,
                to_read as u32,
                &mut read,
            )
        };
        if ok == 0 {
            response.truncate(start);
            break;
        }
        response.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }

    if response.len() < 12 {
        return Err("DoH yanıtı eksik veya geçersiz.".to_string());
    }
    Ok(response)
}

/// Builds an inbound UDP DNS reply packet by swapping IPv4/IPv6 src/dst addresses
/// and UDP src/dst ports from `orig_query_pkt`, updating lengths, and copying `dns_reply_payload`.
pub fn build_inbound_udp_reply(orig_query_pkt: &[u8], dns_reply_payload: &[u8]) -> Option<Vec<u8>> {
    let ip = parse_ip_header(orig_query_pkt)?;
    let (udp_offset, payload_offset, src_port, dst_port) = parse_udp_bounds(orig_query_pkt, &ip)?;

    let udp_len = 8usize.checked_add(dns_reply_payload.len())?;
    let total_pkt_len = payload_offset.checked_add(dns_reply_payload.len())?;
    if udp_len > u16::MAX as usize || total_pkt_len > u16::MAX as usize {
        return None;
    }

    let mut reply = Vec::with_capacity(total_pkt_len);
    reply.extend_from_slice(&orig_query_pkt[..payload_offset]);
    reply.extend_from_slice(dns_reply_payload);

    match ip {
        IpHeaderInfo::V4 { src, dst, .. } => {
            // Total length
            reply[2..4].copy_from_slice(&(total_pkt_len as u16).to_be_bytes());
            // TTL
            reply[8] = 64;
            // Zero IPv4 header checksum
            reply[10] = 0;
            reply[11] = 0;
            // Swap Src and Dst IPv4
            reply[12..16].copy_from_slice(&dst);
            reply[16..20].copy_from_slice(&src);
        }
        IpHeaderInfo::V6 { src, dst, .. } => {
            let v6_payload_len = total_pkt_len.checked_sub(40)?;
            if v6_payload_len > u16::MAX as usize {
                return None;
            }
            reply[4..6].copy_from_slice(&(v6_payload_len as u16).to_be_bytes());
            reply[7] = 64; // Hop Limit
            // Swap Src and Dst IPv6
            reply[8..24].copy_from_slice(&dst);
            reply[24..40].copy_from_slice(&src);
        }
    }

    // Swap UDP Src and Dst ports
    reply[udp_offset..udp_offset + 2].copy_from_slice(&dst_port.to_be_bytes());
    reply[udp_offset + 2..udp_offset + 4].copy_from_slice(&src_port.to_be_bytes());
    // UDP length
    reply[udp_offset + 4..udp_offset + 6].copy_from_slice(&(udp_len as u16).to_be_bytes());
    // Zero UDP checksum
    reply[udp_offset + 6] = 0;
    reply[udp_offset + 7] = 0;

    Some(reply)
}

/// Thread-safe set of resolved target IPs (with 10-minute TTL) used to selectively
/// block QUIC (UDP 443) ONLY on DPI-targeted domains without touching games.
pub struct TargetIpSet {
    entries: RwLock<HashMap<IpAddr, Instant>>,
}

impl Default for TargetIpSet {
    fn default() -> Self {
        Self::new()
    }
}

impl TargetIpSet {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
        }
    }

    pub fn insert_ips(&self, ips: &[IpAddr]) {
        if ips.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.entries.write() {
            let now = Instant::now();
            if guard.len() > 2048 {
                guard.retain(|_, ts| now.duration_since(*ts) < TARGET_IP_TTL);
            }
            for &ip in ips {
                guard.insert(ip, now);
            }
        }
    }

    pub fn contains(&self, ip: &IpAddr) -> bool {
        if let Ok(guard) = self.entries.read() {
            if let Some(ts) = guard.get(ip) {
                return ts.elapsed() < TARGET_IP_TTL;
            }
        }
        false
    }
}

struct DohJob {
    orig_pkt: Vec<u8>,
    addr: WinDivertAddress,
    qname: String,
    qtype: u16,
    tx_id: u16,
    wire_query: Vec<u8>,
}

type DnsCacheMap = HashMap<(String, u16), (Vec<u8>, Instant)>;
type NatTableMap = HashMap<(IpAddr, u16), ([u8; 4], u16, Instant)>;

pub struct DnsHandler {
    lib: Arc<WinDivertLib>,
    send_handle: usize,
    config: Arc<RwLock<AppConfig>>,
    stats: Arc<EngineStats>,
    target_ips: Arc<TargetIpSet>,
    cache: Arc<RwLock<DnsCacheMap>>,
    senders: Vec<mpsc::SyncSender<DohJob>>,
    next_worker: AtomicUsize,
    workers: Vec<JoinHandle<()>>,
    alive: Arc<AtomicBool>,
    nat_table: Mutex<NatTableMap>,
}

impl DnsHandler {
    pub fn new(
        lib: Arc<WinDivertLib>,
        send_handle: usize,
        config: Arc<RwLock<AppConfig>>,
        stats: Arc<EngineStats>,
        target_ips: Arc<TargetIpSet>,
    ) -> Self {
        let cache: Arc<RwLock<DnsCacheMap>> = Arc::new(RwLock::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let mut senders = Vec::with_capacity(DOH_WORKER_COUNT);
        let mut workers = Vec::with_capacity(DOH_WORKER_COUNT);

        for idx in 0..DOH_WORKER_COUNT {
            let (tx, rx) = mpsc::sync_channel::<DohJob>(DOH_CHANNEL_CAP);
            senders.push(tx);

            let w_lib = Arc::clone(&lib);
            let w_cfg = Arc::clone(&config);
            let w_stats = Arc::clone(&stats);
            let w_targets = Arc::clone(&target_ips);
            let w_cache = Arc::clone(&cache);
            let w_alive = Arc::clone(&alive);
            let w_handle = send_handle;

            let handle = thread::Builder::new()
                .name(format!("hqxDPI-doh-{idx}"))
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        if !w_alive.load(Ordering::Acquire) {
                            break;
                        }
                        let (provider, is_target) = match w_cfg.read() {
                            Ok(cfg) => (cfg.doh_provider, should_apply_dpi(&job.qname, &cfg)),
                            Err(_) => (DohProvider::Cloudflare, false),
                        };

                        match doh_query_winhttp(provider, &job.wire_query, 3000) {
                            Ok(mut dns_reply) => {
                                if !w_alive.load(Ordering::Acquire) {
                                    break;
                                }
                                // Ensure Transaction ID matches the original query
                                if dns_reply.len() >= 2 {
                                    let id_bytes = job.tx_id.to_be_bytes();
                                    dns_reply[0] = id_bytes[0];
                                    dns_reply[1] = id_bytes[1];
                                }

                                // Update cache
                                if let Ok(mut c) = w_cache.write() {
                                    let now = Instant::now();
                                    if c.len() > 1024 {
                                        c.retain(|_, (_, ts)| now.duration_since(*ts) < DNS_CACHE_TTL);
                                    }
                                    c.insert((job.qname.clone(), job.qtype), (dns_reply.clone(), now));
                                }

                                if is_target {
                                    let ips = extract_dns_answer_ips(&dns_reply);
                                    w_targets.insert_ips(&ips);
                                }

                                if let Some(mut reply_pkt) =
                                    build_inbound_udp_reply(&job.orig_pkt, &dns_reply)
                                {
                                    let mut reply_addr = job.addr;
                                    reply_addr.set_outbound(false);
                                    reply_addr.clear_checksum_flags();
                                    w_lib.calc_checksums(&mut reply_pkt, &mut reply_addr, 0);
                                    let _ = w_lib.send(
                                        w_handle as *mut c_void,
                                        &reply_pkt,
                                        &reply_addr,
                                    );
                                    w_stats
                                        .dns_queries_protected
                                        .fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            Err(_) => {
                                if !w_alive.load(Ordering::Acquire) {
                                    break;
                                }
                                // Fail-open: forward original DNS query so internet never stalls
                                let _ = w_lib.send(
                                    w_handle as *mut c_void,
                                    &job.orig_pkt,
                                    &job.addr,
                                );
                            }
                        }
                    }
                })
                .expect("DoH worker thread spawn failed");

            workers.push(handle);
        }

        Self {
            lib,
            send_handle,
            config,
            stats,
            target_ips,
            cache,
            senders,
            next_worker: AtomicUsize::new(0),
            workers,
            alive,
            nat_table: Mutex::new(HashMap::new()),
        }
    }

    /// Handles an outbound UDP port 53 packet.
    /// Returns `true` if the packet was consumed/handled, or `false` if caller should forward it as-is.
    pub fn handle_outbound_dns(&self, pkt: &[u8], addr: &WinDivertAddress) -> bool {
        let (dns_mode, port_redir_provider) = match self.config.read() {
            Ok(cfg) => (cfg.dns_mode, cfg.port_redirect_provider),
            Err(_) => return false,
        };

        match dns_mode {
            DnsMode::SystemDefault => false,
            DnsMode::EncryptedDoH => self.handle_outbound_doh(pkt, addr),
            DnsMode::PortRedirect => {
                self.handle_outbound_port_redirect(pkt, addr, port_redir_provider.ipv4_octets(), port_redir_provider.port())
            }
        }
    }

    fn handle_outbound_doh(&self, pkt: &[u8], addr: &WinDivertAddress) -> bool {
        let Some(ip) = parse_ip_header(pkt) else {
            return false;
        };
        let Some((_, payload_offset, _, _)) = parse_udp_bounds(pkt, &ip) else {
            return false;
        };
        let pkt_end = ip.packet_end().min(pkt.len());
        if payload_offset + 12 > pkt_end {
            return false;
        }
        let dns_payload = &pkt[payload_offset..pkt_end];
        let Some((qname, qtype)) = parse_dns_qname(dns_payload) else {
            return false;
        };
        let tx_id = u16::from_be_bytes([dns_payload[0], dns_payload[1]]);

        // Fast path: check in-memory TTL cache
        let cached_reply = self.cache.read().ok().and_then(|guard| {
            guard.get(&(qname.clone(), qtype)).and_then(|(resp, ts)| {
                if ts.elapsed() < DNS_CACHE_TTL {
                    Some(resp.clone())
                } else {
                    None
                }
            })
        });

        if let Some(mut dns_reply) = cached_reply {
            if dns_reply.len() >= 2 {
                let id_bytes = tx_id.to_be_bytes();
                dns_reply[0] = id_bytes[0];
                dns_reply[1] = id_bytes[1];
            }
            if let Ok(cfg) = self.config.read() {
                if should_apply_dpi(&qname, &cfg) {
                    let ips = extract_dns_answer_ips(&dns_reply);
                    self.target_ips.insert_ips(&ips);
                }
            }
            if let Some(mut reply_pkt) = build_inbound_udp_reply(pkt, &dns_reply) {
                let mut reply_addr = *addr;
                reply_addr.set_outbound(false);
                reply_addr.clear_checksum_flags();
                self.lib.calc_checksums(&mut reply_pkt, &mut reply_addr, 0);
                let _ = self
                    .lib
                    .send(self.send_handle as *mut c_void, &reply_pkt, &reply_addr);
                self.stats
                    .dns_queries_protected
                    .fetch_add(1, Ordering::Relaxed);
                return true;
            }
        }

        // Dispatch to one of the 4 background DoH workers
        if self.senders.is_empty() {
            return false;
        }
        let worker_idx = self.next_worker.fetch_add(1, Ordering::Relaxed) % self.senders.len();
        let job = DohJob {
            orig_pkt: pkt.to_vec(),
            addr: *addr,
            qname,
            qtype,
            tx_id,
            wire_query: dns_payload.to_vec(),
        };

        self.senders[worker_idx].try_send(job).is_ok()
    }

    fn handle_outbound_port_redirect(
        &self,
        pkt: &[u8],
        addr: &WinDivertAddress,
        target_ipv4: [u8; 4],
        target_port: u16,
    ) -> bool {
        let Some(ip) = parse_ip_header(pkt) else {
            return false;
        };
        let IpHeaderInfo::V4 { src, dst, .. } = ip else {
            return false;
        };
        let Some((udp_offset, _, src_port, dst_port)) = parse_udp_bounds(pkt, &ip) else {
            return false;
        };

        // Record NAT mapping so inbound reply can be restored to original DNS server IP & port
        if let Ok(mut nat) = self.nat_table.lock() {
            let now = Instant::now();
            if nat.len() > 512 {
                nat.retain(|_, (_, _, ts)| now.duration_since(*ts) < NAT_ENTRY_TTL);
            }
            nat.insert((IpAddr::V4(Ipv4Addr::from(src)), src_port), (dst, dst_port, now));
        }

        let mut modified = pkt.to_vec();
        // Rewrite Dst IPv4
        modified[16..20].copy_from_slice(&target_ipv4);
        modified[10] = 0;
        modified[11] = 0;
        // Rewrite Dst UDP port
        modified[udp_offset + 2..udp_offset + 4].copy_from_slice(&target_port.to_be_bytes());
        modified[udp_offset + 6] = 0;
        modified[udp_offset + 7] = 0;

        let mut send_addr = *addr;
        send_addr.clear_checksum_flags();
        self.lib.calc_checksums(&mut modified, &mut send_addr, 0);
        let _ = self
            .lib
            .send(self.send_handle as *mut c_void, &modified, &send_addr);
        self.stats
            .dns_queries_protected
            .fetch_add(1, Ordering::Relaxed);
        true
    }

    /// Handles an inbound UDP packet from the configured PortRedirect DNS port.
    /// Restores the original DNS server IP & port 53 from the NAT table and populates `TargetIpSet`.
    pub fn handle_inbound_redirect_dns(
        &self,
        pkt: &mut [u8],
        addr: &mut WinDivertAddress,
    ) -> bool {
        let Some(ip) = parse_ip_header(pkt) else {
            return false;
        };
        let IpHeaderInfo::V4 { dst, .. } = ip else {
            return false;
        };
        let Some((udp_offset, payload_offset, _, dst_port)) = parse_udp_bounds(pkt, &ip) else {
            return false;
        };

        let key = (IpAddr::V4(Ipv4Addr::from(dst)), dst_port);
        let mapping = self.nat_table.lock().ok().and_then(|mut nat| nat.remove(&key));
        let Some((orig_dns_ip, orig_dns_port, ts)) = mapping else {
            return false;
        };
        if ts.elapsed() > NAT_ENTRY_TTL {
            return false;
        }

        // Inspect DNS answer to record target IPs for QUIC blocking
        let pkt_end = ip.packet_end().min(pkt.len());
        if payload_offset + 12 <= pkt_end {
            let dns_payload = &pkt[payload_offset..pkt_end];
            if let Some((qname, _)) = parse_dns_qname(dns_payload) {
                if let Ok(cfg) = self.config.read() {
                    if should_apply_dpi(&qname, &cfg) {
                        let ips = extract_dns_answer_ips(dns_payload);
                        self.target_ips.insert_ips(&ips);
                    }
                }
            }
        }

        // Rewrite Src IPv4 back to original DNS server IP
        pkt[12..16].copy_from_slice(&orig_dns_ip);
        pkt[10] = 0;
        pkt[11] = 0;
        // Rewrite Src UDP port back to original port (53)
        pkt[udp_offset..udp_offset + 2].copy_from_slice(&orig_dns_port.to_be_bytes());
        pkt[udp_offset + 6] = 0;
        pkt[udp_offset + 7] = 0;

        addr.clear_checksum_flags();
        self.lib.calc_checksums(pkt, addr, 0);
        let _ = self.lib.send(self.send_handle as *mut c_void, pkt, addr);
        true
    }

    pub fn shutdown(&mut self) {
        // Signal workers to stop and drop senders so idle workers exit immediately
        // without blocking UI shutdown on any in-flight WinHTTP timeout.
        self.alive.store(false, Ordering::SeqCst);
        self.senders.clear();
        self.workers.clear();
        self.stats
            .push_log(LogKind::DnsProtected, "DNS koruma işçileri kapatıldı.");
    }
}

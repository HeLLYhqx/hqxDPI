#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod dns_handler;
mod dpi_engine;
mod gui;
mod packet_parser;
mod profile_tester;
mod service_ipc;
mod startup;
mod tray;
mod ui_widgets;
mod windivert_ffi;

use crate::config::{
    decide_domain, AppConfig, DnsMode, DohProvider, DpiDecision, FilterMode,
};
use crate::dns_handler::{build_dns_query_packet, doh_query_winhttp};
use crate::dpi_engine::DpiEngine;
use crate::packet_parser::{
    build_fake_tcp_packet, build_split_tcp_packets, corrupt_tcp_checksum, extract_dns_answer_ips,
    extract_tls_sni,
};
use crate::windivert_ffi::{
    WinDivertAddress, WinDivertLib, WINDIVERT_HELPER_NO_TCP_CHECKSUM, WINDIVERT_LAYER_NETWORK,
};
use std::path::Path;
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--service") {
        let _ = service_ipc::run_as_windows_service();
        return;
    }

    if args.iter().any(|a| a == "--self-test") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let exit_code = run_self_test();
        std::process::exit(exit_code);
    }

    let start_minimized = args.iter().any(|a| a == "--minimized");

    // Ensure single GUI instance (wakes existing tray/window if already running).
    let single_instance = match startup::SingleInstanceGuard::try_acquire_or_wake_existing() {
        Some(guard) => Some(guard),
        None => return,
    };

    // Elevation is handled natively by the embedded Windows UAC manifest (`requireAdministrator`).
    if let Err(err) = gui::run_gui(start_minimized, single_instance) {
        eprintln!("hqxDPI GUI hatası: {err}");
    }
}

fn build_synthetic_ipv4_tls_packet(sni: &str) -> Vec<u8> {
    let sni_bytes = sni.as_bytes();
    let sni_list_len = 1 + 2 + sni_bytes.len();
    let ext_len = 2 + 2 + 2 + sni_list_len;
    let body_len = 2 + 32 + 1 + 2 + 2 + 1 + 1 + 2 + ext_len;
    let record_len = 4 + body_len;

    let mut tls = Vec::with_capacity(5 + record_len);
    tls.extend_from_slice(&[0x16, 0x03, 0x01]);
    tls.extend_from_slice(&(record_len as u16).to_be_bytes());
    tls.push(0x01); // ClientHello
    tls.push(((body_len >> 16) & 0xFF) as u8);
    tls.push(((body_len >> 8) & 0xFF) as u8);
    tls.push((body_len & 0xFF) as u8);
    tls.extend_from_slice(&[0x03, 0x03]); // TLS 1.2
    tls.extend_from_slice(&[0xAA; 32]); // Random
    tls.push(0x00); // Session ID len
    tls.extend_from_slice(&[0x00, 0x02, 0x13, 0x01]); // Cipher suites
    tls.extend_from_slice(&[0x01, 0x00]); // Compression
    tls.extend_from_slice(&(ext_len as u16).to_be_bytes());
    tls.extend_from_slice(&[0x00, 0x00]); // SNI extension type
    tls.extend_from_slice(&((2 + sni_list_len) as u16).to_be_bytes());
    tls.extend_from_slice(&(sni_list_len as u16).to_be_bytes());
    tls.push(0x00); // host_name
    tls.extend_from_slice(&(sni_bytes.len() as u16).to_be_bytes());
    tls.extend_from_slice(sni_bytes);

    let total_len = (20 + 20 + tls.len()) as u16;
    let mut pkt = Vec::with_capacity(total_len as usize);
    // IPv4 Header (20 bytes)
    pkt.extend_from_slice(&[
        0x45,
        0x00,
        (total_len >> 8) as u8,
        (total_len & 0xFF) as u8,
        0x12,
        0x34,
        0x40,
        0x00,
        64,
        6, // TCP
        0x00,
        0x00,
        192,
        168,
        1,
        10,
        162,
        159,
        135,
        232,
    ]);
    // TCP Header (20 bytes)
    pkt.extend_from_slice(&[
        0xC0, 0x01, // Src port 49153
        0x01, 0xBB, // Dst port 443
        0x00, 0x00, 0x01, 0x00, // Seq 256
        0x00, 0x00, 0x00, 0x01, // Ack 1
        0x50, 0x18, // Header len 20, PSH+ACK
        0xFA, 0xF0, // Window
        0x00, 0x00, // Checksum
        0x00, 0x00, // Urgent
    ]);
    pkt.extend_from_slice(&tls);
    pkt
}

fn run_self_test() -> i32 {
    let mut all_ok = true;
    println!("=== hqxDPI Self-Test Suite ===");

    // 1. Default config & Anti-Cheat Shield invariants
    let mut cfg = AppConfig::default();
    let cfg_ok = cfg.filter_mode == FilterMode::WhitelistOnly
        && !cfg.minimize_to_tray_on_close
        && cfg.anti_cheat_shield_enabled
        && decide_domain("valorant.com", &cfg) == DpiDecision::BypassAntiCheatShield
        && decide_domain("store.steampowered.com", &cfg) == DpiDecision::BypassAntiCheatShield
        && decide_domain("api.battleye.com", &cfg) == DpiDecision::BypassAntiCheatShield
        && decide_domain("online.ziraatbank.com.tr", &cfg) == DpiDecision::BypassAntiCheatShield
        && decide_domain("gateway.discord.gg", &cfg) == DpiDecision::ApplyDpi
        && decide_domain("apis.roblox.com", &cfg) == DpiDecision::ApplyDpi;
    if cfg_ok {
        println!("[PASS] Default Config & Anti-Cheat Shield invariants");
    } else {
        println!("[FAIL] Default Config & Anti-Cheat Shield invariants");
        all_ok = false;
    }

    // 2. Font check (Turkish Segoe UI)
    if Path::new(r"C:\Windows\Fonts\segoeui.ttf").exists() {
        println!("[PASS] Turkish UI font available (C:\\Windows\\Fonts\\segoeui.ttf)");
    } else {
        println!("[WARN] segoeui.ttf not found (will use built-in fallback)");
    }

    // 3. WinDivert dynamic load + filter compilation + checksum calculation
    match WinDivertLib::load() {
        Ok(lib) => {
            println!("[PASS] WinDivert.dll dynamic load");

            let mut filters_ok = true;
            for dns_mode in [
                DnsMode::EncryptedDoH,
                DnsMode::PortRedirect,
                DnsMode::SystemDefault,
            ] {
                cfg.dns_mode = dns_mode;
                let filter = DpiEngine::build_filter_string(&cfg);
                if let Err(e) = lib.compile_filter(&filter, WINDIVERT_LAYER_NETWORK) {
                    println!("[FAIL] Filter compile failed for {dns_mode:?}: {e}");
                    filters_ok = false;
                }
            }
            if filters_ok {
                println!("[PASS] All WinDivert filter strings compiled cleanly");
            } else {
                all_ok = false;
            }

            // 4. Synthetic TLS SNI + Split + Fake + WinDivertHelperCalcChecksums
            let pkt = build_synthetic_ipv4_tls_packet("discord.com");
            let sni_ok = extract_tls_sni(&pkt[40..])
                .map(|(h, _)| h == "discord.com")
                .unwrap_or(false);
            let split_ok = match build_split_tcp_packets(&pkt, 2) {
                Some((mut seg1, mut seg2)) => {
                    let mut a1 = WinDivertAddress::new_zeroed();
                    let mut a2 = WinDivertAddress::new_zeroed();
                    a1.set_outbound(true);
                    a2.set_outbound(true);
                    lib.calc_checksums(&mut seg1, &mut a1, 0)
                        && lib.calc_checksums(&mut seg2, &mut a2, 0)
                }
                None => false,
            };
            let fake_ok = match build_fake_tcp_packet(&pkt, 3) {
                Some(mut fake) => {
                    let mut af = WinDivertAddress::new_zeroed();
                    af.set_outbound(true);
                    let ok = lib.calc_checksums(&mut fake, &mut af, 0);
                    corrupt_tcp_checksum(&mut fake);
                    af.clear_tcp_checksum_flag();
                    let _ = lib.calc_checksums(&mut fake, &mut af, WINDIVERT_HELPER_NO_TCP_CHECKSUM);
                    ok && fake[8] == 3
                }
                None => false,
            };

            if sni_ok && split_ok && fake_ok {
                println!("[PASS] TLS SNI parse, TCP split, Fake TTL/Bad-Checksum & WinDivert checksums");
            } else {
                println!("[FAIL] Packet manipulation (sni={sni_ok}, split={split_ok}, fake={fake_ok})");
                all_ok = false;
            }
        }
        Err(e) => {
            println!("[FAIL] WinDivert.dll dynamic load: {e}");
            all_ok = false;
        }
    }

    // 5. Live Encrypted DoH query via WinHTTP to Cloudflare 1.1.1.1
    let dns_query = build_dns_query_packet("discord.com", 0x4242);
    match doh_query_winhttp(DohProvider::Cloudflare, &dns_query, 4000) {
        Ok(reply) => {
            let ips = extract_dns_answer_ips(&reply);
            if !ips.is_empty() {
                println!(
                    "[PASS] Live Encrypted DoH (1.1.1.1) resolved discord.com -> {:?}",
                    ips
                );
            } else {
                println!("[FAIL] Live Encrypted DoH returned no answer IPs (len={})", reply.len());
                all_ok = false;
            }
        }
        Err(e) => {
            println!("[FAIL] Live Encrypted DoH query failed: {e}");
            all_ok = false;
        }
    }

    if all_ok {
        println!("=== ALL SELF-TESTS PASSED ===");
        0
    } else {
        println!("=== SELF-TEST FAILED ===");
        1
    }
}

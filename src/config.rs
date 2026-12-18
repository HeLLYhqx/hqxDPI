use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Maximum number of live activity log entries kept in memory.
pub const MAX_LOG_ENTRIES: usize = 60;

/// Built-in immutable Anti-Cheat, Game & Banking protection domains.
/// Traffic to these domains is NEVER modified by DPI fragmentation in any mode.
pub const PROTECTED_ANTICHEAT_AND_BANK_DOMAINS: &[&str] = &[
    // Riot Games / Vanguard
    "riotgames.com",
    "pvp.net",
    "valorant.com",
    "leagueoflegends.com",
    "riotcdn.net",
    "rgpub.io",
    // Valve / Steam / VAC Live
    "steampowered.com",
    "steamcommunity.com",
    "steamstatic.com",
    "steamcontent.com",
    "valve.net",
    "csgo.com",
    // BattlEye & EasyAntiCheat & Major Game Platforms
    "battleye.com",
    "easyanticheat.net",
    "epicgames.com",
    "unrealengine.com",
    "ea.com",
    "origin.com",
    "ubisoft.com",
    "ubi.com",
    "faceit.com",
    "battle.net",
    "blizzard.com",
    // Turkish Public Institutions
    "gov.tr",
    "edu.tr",
    "bel.tr",
    "k12.tr",
    "turkiye.gov.tr",
    "e-devlet.gov.tr",
    // Major Turkish Banks & Payment Providers
    "ziraatbank.com.tr",
    "garantibbva.com.tr",
    "isbank.com.tr",
    "akbank.com",
    "yapikredi.com.tr",
    "vakifbank.com.tr",
    "halkbank.com.tr",
    "qnb.com.tr",
    "qnbfinansbank.com",
    "enpara.com",
    "papara.com",
    "denizbank.com",
    "teb.com.tr",
    "ing.com.tr",
];

/// Clean, family-safe preset domain packs for Whitelist mode.
pub const PRESET_DISCORD_DOMAINS: &[&str] = &[
    "discord.com",
    "discordapp.com",
    "discordapp.net",
    "discord.media",
    "discord.gg",
    "discordcdn.com",
    "discord.co",
    "discordstatus.com",
    "dis.gd",
];

pub const PRESET_ROBLOX_DOMAINS: &[&str] = &[
    "roblox.com",
    "rbxcdn.com",
    "robloxlabs.com",
    "rbx.com",
];

pub const PRESET_SOCIAL_TOOLS_DOMAINS: &[&str] = &[
    "wattpad.com",
    "imgur.com",
    "pastebin.com",
    "goodreads.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterMode {
    /// Default: Apply DPI bypass ONLY to domains in `whitelist`.
    WhitelistOnly,
    /// Apply DPI bypass to all domains EXCEPT `blacklist` and the Anti-Cheat Shield.
    AllExceptBlacklist,
}

impl Default for FilterMode {
    fn default() -> Self {
        Self::WhitelistOnly
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IspProfile {
    GeneralTurkey,
    SuperonlineMode1,
    SuperonlineMode2,
    KablonetVodafone,
    Custom,
}

impl Default for IspProfile {
    fn default() -> Self {
        Self::GeneralTurkey
    }
}

impl IspProfile {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::GeneralTurkey => "Genel Türkiye (Türk Telekom / TurkNet / Netspeed)",
            Self::SuperonlineMode1 => "Superonline Fiber — Mod 1 (Önerilen)",
            Self::SuperonlineMode2 => "Superonline Fiber — Mod 2 (Alternatif Agresif)",
            Self::KablonetVodafone => "Kablonet / Vodafone Net",
            Self::Custom => "Özel (Gelişmiş Ayarlar)",
        }
    }

    pub fn short_name(&self) -> &'static str {
        match self {
            Self::GeneralTurkey => "Genel Türkiye",
            Self::SuperonlineMode1 => "Superonline Mod 1",
            Self::SuperonlineMode2 => "Superonline Mod 2",
            Self::KablonetVodafone => "Kablonet / Vodafone",
            Self::Custom => "Özel Profil",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::GeneralTurkey => "SNI orta nokta parçalama, ters segment ve hatalı checksum sahte paket. Çoğu İSS için idealdir.",
            Self::SuperonlineMode1 => "Superonline DPI kutuları için düşük TTL (3) + hatalı checksum sahte paket + SNI parçalama.",
            Self::SuperonlineMode2 => "Katı fiber hatlar için 1-byte ön parçalama, agresif ters segment ve sahte TLS paketi.",
            Self::KablonetVodafone => "Kablonet ve Vodafone için 2-byte ters segmentasyon ve akıllı sahte paket.",
            Self::Custom => "Parçalama konumu, TTL ve sahte paket ayarlarını elle özelleştirin.",
        }
    }

    pub fn effective_params(&self, custom: &CustomDpiParams) -> CustomDpiParams {
        match self {
            Self::GeneralTurkey => CustomDpiParams {
                split_pos: 2,
                split_at_sni: true,
                reverse_frag: true,
                fake_packet_enabled: true,
                fake_bad_checksum: true,
                fake_ttl: 4,
                http_host_mix_case: true,
                block_quic_on_targets: true,
            },
            Self::SuperonlineMode1 => CustomDpiParams {
                split_pos: 2,
                split_at_sni: true,
                reverse_frag: true,
                fake_packet_enabled: true,
                fake_bad_checksum: true,
                fake_ttl: 3,
                http_host_mix_case: true,
                block_quic_on_targets: true,
            },
            Self::SuperonlineMode2 => CustomDpiParams {
                split_pos: 1,
                split_at_sni: false,
                reverse_frag: true,
                fake_packet_enabled: true,
                fake_bad_checksum: true,
                fake_ttl: 3,
                http_host_mix_case: true,
                block_quic_on_targets: true,
            },
            Self::KablonetVodafone => CustomDpiParams {
                split_pos: 2,
                split_at_sni: true,
                reverse_frag: true,
                fake_packet_enabled: true,
                fake_bad_checksum: true,
                fake_ttl: 5,
                http_host_mix_case: true,
                block_quic_on_targets: true,
            },
            Self::Custom => custom.clone(),
        }
    }

    pub fn all_auto_test_candidates() -> &'static [IspProfile] {
        &[
            IspProfile::GeneralTurkey,
            IspProfile::SuperonlineMode1,
            IspProfile::SuperonlineMode2,
            IspProfile::KablonetVodafone,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDpiParams {
    pub split_pos: usize,
    pub split_at_sni: bool,
    pub reverse_frag: bool,
    pub fake_packet_enabled: bool,
    pub fake_bad_checksum: bool,
    pub fake_ttl: u8,
    pub http_host_mix_case: bool,
    pub block_quic_on_targets: bool,
}

impl Default for CustomDpiParams {
    fn default() -> Self {
        IspProfile::GeneralTurkey.effective_params(&Self {
            split_pos: 2,
            split_at_sni: true,
            reverse_frag: true,
            fake_packet_enabled: true,
            fake_bad_checksum: true,
            fake_ttl: 4,
            http_host_mix_case: true,
            block_quic_on_targets: true,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DohProvider {
    Cloudflare,
    Quad9,
    Google,
    AdGuard,
}

impl Default for DohProvider {
    fn default() -> Self {
        Self::Cloudflare
    }
}

impl DohProvider {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Cloudflare => "Cloudflare (1.1.1.1 — En Hızlı)",
            Self::Quad9 => "Quad9 (9.9.9.9 — Güvenlik Odaklı)",
            Self::Google => "Google (8.8.8.8)",
            Self::AdGuard => "AdGuard (94.140.14.14 — Reklam Korumalı)",
        }
    }

    pub fn host_ip(&self) -> &'static str {
        match self {
            Self::Cloudflare => "1.1.1.1",
            Self::Quad9 => "9.9.9.9",
            Self::Google => "8.8.8.8",
            Self::AdGuard => "94.140.14.14",
        }
    }

    pub fn path(&self) -> &'static str {
        "/dns-query"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortRedirectProvider {
    AdGuard5353,
    OpenDns443,
    Yandex1253,
}

impl Default for PortRedirectProvider {
    fn default() -> Self {
        Self::AdGuard5353
    }
}

impl PortRedirectProvider {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::AdGuard5353 => "AdGuard DNS (94.140.14.14 : 5353)",
            Self::OpenDns443 => "OpenDNS (208.67.222.222 : 443)",
            Self::Yandex1253 => "Yandex DNS (77.88.8.8 : 1253)",
        }
    }

    pub fn ipv4_octets(&self) -> [u8; 4] {
        match self {
            Self::AdGuard5353 => [94, 140, 14, 14],
            Self::OpenDns443 => [208, 67, 222, 222],
            Self::Yandex1253 => [77, 88, 8, 8],
        }
    }

    pub fn port(&self) -> u16 {
        match self {
            Self::AdGuard5353 => 5353,
            Self::OpenDns443 => 443,
            Self::Yandex1253 => 1253,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DnsMode {
    EncryptedDoH,
    PortRedirect,
    SystemDefault,
}

impl Default for DnsMode {
    fn default() -> Self {
        Self::EncryptedDoH
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub filter_mode: FilterMode,
    pub isp_profile: IspProfile,
    pub custom_params: CustomDpiParams,
    pub dns_mode: DnsMode,
    pub doh_provider: DohProvider,
    pub port_redirect_provider: PortRedirectProvider,
    pub anti_cheat_shield_enabled: bool,
    pub whitelist: Vec<String>,
    pub blacklist: Vec<String>,
    /// Option: Minimize to system tray when clicking the window close (X) button.
    /// Defaults to FALSE per user specification.
    pub minimize_to_tray_on_close: bool,
    /// Option: Run automatically at Windows logon (minimized in tray, restoring last state).
    pub run_at_startup: bool,
    /// Remembers whether DPI protection was active so startup restores the last state.
    pub last_engine_running: bool,
    /// Dark theme by default; toggleable to Light theme.
    pub dark_mode: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut whitelist = Vec::new();
        for d in PRESET_DISCORD_DOMAINS {
            whitelist.push((*d).to_string());
        }
        for d in PRESET_ROBLOX_DOMAINS {
            whitelist.push((*d).to_string());
        }

        Self {
            filter_mode: FilterMode::WhitelistOnly,
            isp_profile: IspProfile::GeneralTurkey,
            custom_params: CustomDpiParams::default(),
            dns_mode: DnsMode::EncryptedDoH,
            doh_provider: DohProvider::Cloudflare,
            port_redirect_provider: PortRedirectProvider::AdGuard5353,
            anti_cheat_shield_enabled: true,
            whitelist,
            blacklist: Vec::new(),
            minimize_to_tray_on_close: false,
            run_at_startup: false,
            last_engine_running: false,
            dark_mode: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        exe_dir().join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&content) {
                cfg.sanitize_lists();
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Ayarlar serileştirilemedi: {e}"))?;
        std::fs::write(&path, json).map_err(|e| format!("config.json kaydedilemedi: {e}"))
    }

    pub fn effective_dpi_params(&self) -> CustomDpiParams {
        self.isp_profile.effective_params(&self.custom_params)
    }

    pub fn sanitize_lists(&mut self) {
        self.whitelist = dedup_clean_domains(&self.whitelist);
        self.blacklist = dedup_clean_domains(&self.blacklist);
    }

    pub fn has_preset_pack(&self, pack: &[&str]) -> bool {
        pack.iter()
            .all(|d| self.whitelist.iter().any(|w| w.eq_ignore_ascii_case(d)))
    }

    pub fn toggle_preset_pack(&mut self, pack: &[&str], enable: bool) {
        if enable {
            for &d in pack {
                if !self.whitelist.iter().any(|w| w.eq_ignore_ascii_case(d)) {
                    self.whitelist.push(d.to_string());
                }
            }
        } else {
            self.whitelist
                .retain(|w| !pack.iter().any(|&d| w.eq_ignore_ascii_case(d)));
        }
    }

    pub fn add_to_whitelist(&mut self, raw: &str) -> Option<String> {
        let clean = normalize_domain(raw)?;
        if !self.whitelist.iter().any(|w| w == &clean) {
            self.whitelist.push(clean.clone());
        }
        Some(clean)
    }

    pub fn add_to_blacklist(&mut self, raw: &str) -> Option<String> {
        let clean = normalize_domain(raw)?;
        if !self.blacklist.iter().any(|b| b == &clean) {
            self.blacklist.push(clean.clone());
        }
        Some(clean)
    }
}

/// Returns the directory containing the currently running `hqxDPI.exe`.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Normalizes user input such as `https://www.Discord.com/channels/123` into `discord.com`.
pub fn normalize_domain(input: &str) -> Option<String> {
    let mut s = input.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix("https://") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("http://") {
        s = rest.to_string();
    }
    if let Some(idx) = s.find('/') {
        s.truncate(idx);
    }
    if let Some(idx) = s.find('?') {
        s.truncate(idx);
    }
    if let Some(idx) = s.find(':') {
        s.truncate(idx);
    }
    while let Some(rest) = s.strip_prefix("*.") {
        s = rest.to_string();
    }
    if let Some(rest) = s.strip_prefix("www.") {
        s = rest.to_string();
    }
    s = s.trim_matches('.').to_string();
    if s.is_empty() || !s.contains('.') || s.contains(char::is_whitespace) {
        return None;
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return None;
    }
    Some(s)
}

fn dedup_clean_domains(list: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        if let Some(clean) = normalize_domain(item) {
            if !out.contains(&clean) {
                out.push(clean);
            }
        }
    }
    out
}

/// Checks whether `host` equals `pattern` or is a subdomain (`*.pattern`).
pub fn domain_matches(host: &str, pattern: &str) -> bool {
    let h = host.trim_end_matches('.');
    let p = pattern.trim_end_matches('.');
    if h.eq_ignore_ascii_case(p) {
        return true;
    }
    if h.len() > p.len() + 1 {
        let split_at = h.len() - p.len();
        if h.as_bytes()[split_at - 1] == b'.' && h[split_at..].eq_ignore_ascii_case(p) {
            return true;
        }
    }
    false
}

pub fn is_protected_anticheat_or_bank(host: &str) -> bool {
    PROTECTED_ANTICHEAT_AND_BANK_DOMAINS
        .iter()
        .any(|&p| domain_matches(host, p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiDecision {
    ApplyDpi,
    BypassAntiCheatShield,
    BypassFilter,
}

/// Decides whether DPI bypass should be applied to `host` under `cfg`.
pub fn decide_domain(host: &str, cfg: &AppConfig) -> DpiDecision {
    if cfg.anti_cheat_shield_enabled && is_protected_anticheat_or_bank(host) {
        return DpiDecision::BypassAntiCheatShield;
    }
    match cfg.filter_mode {
        FilterMode::WhitelistOnly => {
            if cfg.whitelist.iter().any(|w| domain_matches(host, w)) {
                DpiDecision::ApplyDpi
            } else {
                DpiDecision::BypassFilter
            }
        }
        FilterMode::AllExceptBlacklist => {
            if cfg.blacklist.iter().any(|b| domain_matches(host, b)) {
                DpiDecision::BypassFilter
            } else {
                DpiDecision::ApplyDpi
            }
        }
    }
}

pub fn should_apply_dpi(host: &str, cfg: &AppConfig) -> bool {
    decide_domain(host, cfg) == DpiDecision::ApplyDpi
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogKind {
    DpiApplied,
    AntiCheatBypass,
    DnsProtected,
    Info,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub kind: LogKind,
    pub message: String,
}

pub struct EngineStats {
    pub packets_inspected: AtomicU64,
    pub sni_fragmented: AtomicU64,
    pub dns_queries_protected: AtomicU64,
    pub anticheat_bypassed: AtomicU64,
    pub logs: Mutex<VecDeque<LogEntry>>,
}

impl Default for EngineStats {
    fn default() -> Self {
        Self {
            packets_inspected: AtomicU64::new(0),
            sni_fragmented: AtomicU64::new(0),
            dns_queries_protected: AtomicU64::new(0),
            anticheat_bypassed: AtomicU64::new(0),
            logs: Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)),
        }
    }
}

impl EngineStats {
    pub fn push_log(&self, kind: LogKind, message: impl Into<String>) {
        if let Ok(mut guard) = self.logs.lock() {
            if guard.len() >= MAX_LOG_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(LogEntry {
                kind,
                message: message.into(),
            });
        }
    }

    pub fn snapshot(&self) -> StatsSnapshot {
        let logs = self
            .logs
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default();
        StatsSnapshot {
            packets_inspected: self.packets_inspected.load(Ordering::Relaxed),
            sni_fragmented: self.sni_fragmented.load(Ordering::Relaxed),
            dns_queries_protected: self.dns_queries_protected.load(Ordering::Relaxed),
            anticheat_bypassed: self.anticheat_bypassed.load(Ordering::Relaxed),
            logs,
        }
    }

    pub fn reset(&self) {
        self.packets_inspected.store(0, Ordering::Relaxed);
        self.sni_fragmented.store(0, Ordering::Relaxed);
        self.dns_queries_protected.store(0, Ordering::Relaxed);
        self.anticheat_bypassed.store(0, Ordering::Relaxed);
        if let Ok(mut guard) = self.logs.lock() {
            guard.clear();
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatsSnapshot {
    pub packets_inspected: u64,
    pub sni_fragmented: u64,
    pub dns_queries_protected: u64,
    pub anticheat_bypassed: u64,
    pub logs: Vec<LogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcRequest {
    GetStatus,
    Start,
    Stop,
    ReloadConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub engine_running: bool,
    pub message: String,
    pub stats: StatsSnapshot,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_spec() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.filter_mode, FilterMode::WhitelistOnly);
        assert!(!cfg.minimize_to_tray_on_close);
        assert!(!cfg.run_at_startup);
        assert!(cfg.anti_cheat_shield_enabled);
        assert!(cfg.dark_mode);
        assert!(cfg.has_preset_pack(PRESET_DISCORD_DOMAINS));
        assert!(cfg.has_preset_pack(PRESET_ROBLOX_DOMAINS));
    }

    #[test]
    fn url_normalization_works() {
        assert_eq!(
            normalize_domain("https://www.Discord.com/channels/@me"),
            Some("discord.com".to_string())
        );
        assert_eq!(
            normalize_domain("  *.roblox.com:443  "),
            Some("roblox.com".to_string())
        );
        assert_eq!(normalize_domain("invalid host"), None);
        assert_eq!(normalize_domain("localhost"), None);
    }

    #[test]
    fn anticheat_and_banks_never_touched_in_any_mode() {
        let mut cfg = AppConfig::default();
        for mode in [FilterMode::WhitelistOnly, FilterMode::AllExceptBlacklist] {
            cfg.filter_mode = mode;
            for protected in [
                "valorant.com",
                "auth.riotgames.com",
                "store.steampowered.com",
                "api.battleye.com",
                "online.ziraatbank.com.tr",
                "giris.turkiye.gov.tr",
            ] {
                assert_eq!(
                    decide_domain(protected, &cfg),
                    DpiDecision::BypassAntiCheatShield,
                    "Failed for {protected} in {mode:?}"
                );
                assert!(!should_apply_dpi(protected, &cfg));
            }
        }
    }

    #[test]
    fn whitelist_and_blacklist_modes_work() {
        let mut cfg = AppConfig::default();
        assert!(should_apply_dpi("gateway.discord.gg", &cfg));
        assert!(should_apply_dpi("apis.roblox.com", &cfg));
        assert!(!should_apply_dpi("example.com", &cfg));

        cfg.filter_mode = FilterMode::AllExceptBlacklist;
        cfg.add_to_blacklist("example.com");
        assert!(!should_apply_dpi("sub.example.com", &cfg));
        assert!(should_apply_dpi("gateway.discord.gg", &cfg));
        assert!(should_apply_dpi("wikipedia.org", &cfg));
    }
}

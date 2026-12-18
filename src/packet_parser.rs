use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const IP_PROTO_TCP: u8 = 6;
const IP_PROTO_UDP: u8 = 17;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpHeaderInfo {
    V4 {
        ihl: usize,
        total_len: usize,
        proto: u8,
        src: [u8; 4],
        dst: [u8; 4],
        ttl_offset: usize,
    },
    V6 {
        header_len: usize,
        payload_len: usize,
        next_header: u8,
        src: [u8; 16],
        dst: [u8; 16],
        hop_offset: usize,
    },
}

impl IpHeaderInfo {
    /// Returns the effective end byte offset of the IP packet inside the slice.
    pub fn packet_end(&self) -> usize {
        match *self {
            IpHeaderInfo::V4 { total_len, .. } => total_len,
            IpHeaderInfo::V6 { payload_len, .. } => 40 + payload_len,
        }
    }

    pub fn dst_ip(&self) -> IpAddr {
        match *self {
            IpHeaderInfo::V4 { dst, .. } => IpAddr::V4(Ipv4Addr::from(dst)),
            IpHeaderInfo::V6 { dst, .. } => IpAddr::V6(Ipv6Addr::from(dst)),
        }
    }

    pub fn src_ip(&self) -> IpAddr {
        match *self {
            IpHeaderInfo::V4 { src, .. } => IpAddr::V4(Ipv4Addr::from(src)),
            IpHeaderInfo::V6 { src, .. } => IpAddr::V6(Ipv6Addr::from(src)),
        }
    }
}

/// Bounds-checked parser for IPv4 and IPv6 headers (including IPv6 extension headers).
pub fn parse_ip_header(pkt: &[u8]) -> Option<IpHeaderInfo> {
    if pkt.is_empty() {
        return None;
    }
    let version = pkt[0] >> 4;
    match version {
        4 => {
            if pkt.len() < 20 {
                return None;
            }
            let ihl = ((pkt[0] & 0x0F) as usize) * 4;
            if ihl < 20 || ihl > pkt.len() {
                return None;
            }
            let total_len = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
            if total_len < ihl || total_len > pkt.len() {
                return None;
            }
            let proto = pkt[9];
            let mut src = [0u8; 4];
            let mut dst = [0u8; 4];
            src.copy_from_slice(&pkt[12..16]);
            dst.copy_from_slice(&pkt[16..20]);
            Some(IpHeaderInfo::V4 {
                ihl,
                total_len,
                proto,
                src,
                dst,
                ttl_offset: 8,
            })
        }
        6 => {
            if pkt.len() < 40 {
                return None;
            }
            let payload_len = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
            let pkt_end = 40usize.checked_add(payload_len)?;
            if pkt_end > pkt.len() {
                return None;
            }
            let mut next_header = pkt[6];
            let mut src = [0u8; 16];
            let mut dst = [0u8; 16];
            src.copy_from_slice(&pkt[8..24]);
            dst.copy_from_slice(&pkt[24..40]);

            // Walk standard IPv6 extension headers safely.
            let mut offset = 40usize;
            for _ in 0..8 {
                match next_header {
                    // Hop-by-Hop (0), Routing (43), Destination Options (60)
                    0 | 43 | 60 => {
                        if offset + 2 > pkt_end {
                            return None;
                        }
                        let nh = pkt[offset];
                        let ext_len = ((pkt[offset + 1] as usize) + 1) * 8;
                        offset = offset.checked_add(ext_len)?;
                        if offset > pkt_end {
                            return None;
                        }
                        next_header = nh;
                    }
                    // Fragment Header (44) - fixed 8 bytes
                    44 => {
                        if offset + 8 > pkt_end {
                            return None;
                        }
                        let nh = pkt[offset];
                        offset += 8;
                        next_header = nh;
                    }
                    _ => break,
                }
            }

            Some(IpHeaderInfo::V6 {
                header_len: offset,
                payload_len,
                next_header,
                src,
                dst,
                hop_offset: 7,
            })
        }
        _ => None,
    }
}

/// Returns `(tcp_offset, payload_offset, src_port, dst_port, seq_num)`.
pub fn parse_tcp_bounds(pkt: &[u8], ip: &IpHeaderInfo) -> Option<(usize, usize, u16, u16, u32)> {
    let (tcp_offset, proto, pkt_end) = match *ip {
        IpHeaderInfo::V4 {
            ihl,
            total_len,
            proto,
            ..
        } => (ihl, proto, total_len),
        IpHeaderInfo::V6 {
            header_len,
            payload_len,
            next_header,
            ..
        } => (header_len, next_header, 40 + payload_len),
    };

    if proto != IP_PROTO_TCP || pkt_end > pkt.len() {
        return None;
    }
    if tcp_offset.checked_add(20)? > pkt_end {
        return None;
    }

    let data_offset = ((pkt[tcp_offset + 12] >> 4) as usize) * 4;
    if data_offset < 20 {
        return None;
    }
    let payload_offset = tcp_offset.checked_add(data_offset)?;
    if payload_offset > pkt_end {
        return None;
    }

    let src_port = u16::from_be_bytes([pkt[tcp_offset], pkt[tcp_offset + 1]]);
    let dst_port = u16::from_be_bytes([pkt[tcp_offset + 2], pkt[tcp_offset + 3]]);
    let seq_num = u32::from_be_bytes([
        pkt[tcp_offset + 4],
        pkt[tcp_offset + 5],
        pkt[tcp_offset + 6],
        pkt[tcp_offset + 7],
    ]);

    Some((tcp_offset, payload_offset, src_port, dst_port, seq_num))
}

/// Returns `(udp_offset, payload_offset, src_port, dst_port)`.
pub fn parse_udp_bounds(pkt: &[u8], ip: &IpHeaderInfo) -> Option<(usize, usize, u16, u16)> {
    let (udp_offset, proto, pkt_end) = match *ip {
        IpHeaderInfo::V4 {
            ihl,
            total_len,
            proto,
            ..
        } => (ihl, proto, total_len),
        IpHeaderInfo::V6 {
            header_len,
            payload_len,
            next_header,
            ..
        } => (header_len, next_header, 40 + payload_len),
    };

    if proto != IP_PROTO_UDP || pkt_end > pkt.len() {
        return None;
    }
    let payload_offset = udp_offset.checked_add(8)?;
    if payload_offset > pkt_end {
        return None;
    }

    let src_port = u16::from_be_bytes([pkt[udp_offset], pkt[udp_offset + 1]]);
    let dst_port = u16::from_be_bytes([pkt[udp_offset + 2], pkt[udp_offset + 3]]);

    Some((udp_offset, payload_offset, src_port, dst_port))
}

/// Extracts `(lowercase_sni, byte_offset_of_sni_in_payload)` from a TLS ClientHello payload.
pub fn extract_tls_sni(payload: &[u8]) -> Option<(String, usize)> {
    // TLS Record header (5 bytes) + Handshake header (4 bytes) + Version (2) + Random (32) = 43 bytes minimum
    if payload.len() < 44 {
        return None;
    }
    // Content Type: Handshake (0x16), Legacy Major Version: 0x03
    if payload[0] != 0x16 || payload[1] != 0x03 || payload[2] > 0x04 {
        return None;
    }
    // Handshake Type: ClientHello (0x01)
    if payload[5] != 0x01 {
        return None;
    }

    let record_len = u16::from_be_bytes([payload[3], payload[4]]) as usize;
    let record_end = (5usize.checked_add(record_len)?).min(payload.len());

    let mut pos = 5 + 4 + 2 + 32; // 43
    if pos >= record_end {
        return None;
    }

    // Session ID
    let session_id_len = payload[pos] as usize;
    pos = pos.checked_add(1)?.checked_add(session_id_len)?;
    if pos + 2 > record_end {
        return None;
    }

    // Cipher Suites
    let cipher_suites_len = u16::from_be_bytes([payload[pos], payload[pos + 1]]) as usize;
    pos = pos.checked_add(2)?.checked_add(cipher_suites_len)?;
    if pos + 1 > record_end {
        return None;
    }

    // Compression Methods
    let compression_len = payload[pos] as usize;
    pos = pos.checked_add(1)?.checked_add(compression_len)?;
    if pos + 2 > record_end {
        return None;
    }

    // Extensions
    let ext_total_len = u16::from_be_bytes([payload[pos], payload[pos + 1]]) as usize;
    pos += 2;
    let ext_end = pos.checked_add(ext_total_len)?.min(record_end);

    while pos + 4 <= ext_end {
        let ext_type = u16::from_be_bytes([payload[pos], payload[pos + 1]]);
        let ext_len = u16::from_be_bytes([payload[pos + 2], payload[pos + 3]]) as usize;
        pos += 4;
        if pos + ext_len > ext_end {
            return None;
        }

        if ext_type == 0x0000 {
            // Server Name Indication extension
            let sni_end = pos + ext_len;
            if pos + 2 > sni_end {
                return None;
            }
            let list_len = u16::from_be_bytes([payload[pos], payload[pos + 1]]) as usize;
            let mut cur = pos + 2;
            let list_end = cur.checked_add(list_len)?.min(sni_end);

            while cur + 3 <= list_end {
                let name_type = payload[cur];
                let name_len = u16::from_be_bytes([payload[cur + 1], payload[cur + 2]]) as usize;
                let name_offset = cur + 3;
                if name_offset + name_len > list_end {
                    return None;
                }
                if name_type == 0x00 && name_len > 0 {
                    let sni_bytes = &payload[name_offset..name_offset + name_len];
                    let sni = std::str::from_utf8(sni_bytes).ok()?.to_ascii_lowercase();
                    return Some((sni, name_offset));
                }
                cur = name_offset + name_len;
            }
            return None;
        }

        pos += ext_len;
    }

    None
}

/// Extracts `(lowercase_host, byte_offset_of_host_header_in_payload)` from an HTTP/1.x request payload.
pub fn extract_http_host(payload: &[u8]) -> Option<(String, usize)> {
    const METHODS: &[&[u8]] = &[
        b"GET ",
        b"POST ",
        b"HEAD ",
        b"PUT ",
        b"DELETE ",
        b"OPTIONS ",
        b"PATCH ",
        b"CONNECT ",
    ];

    if !METHODS.iter().any(|m| payload.starts_with(m)) {
        return None;
    }

    let mut line_start = 0usize;
    while line_start < payload.len() {
        let rest = &payload[line_start..];
        let rel_end = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .unwrap_or(rest.len());
        let line = &rest[..rel_end];

        if line.is_empty() {
            // End of HTTP headers
            break;
        }

        if line.len() >= 5 && line[..5].eq_ignore_ascii_case(b"host:") {
            let val = std::str::from_utf8(&line[5..]).ok()?.trim();
            if val.is_empty() {
                return None;
            }
            let host_no_port = if let Some(stripped) = val.strip_prefix('[') {
                // IPv6 literal host like [::1]:80
                stripped.split(']').next().unwrap_or(val)
            } else {
                val.split(':').next().unwrap_or(val)
            };
            let host = host_no_port.trim().to_ascii_lowercase();
            if host.is_empty() {
                return None;
            }
            return Some((host, line_start));
        }

        if rel_end == rest.len() {
            break;
        }
        line_start += rel_end + 2;
    }

    None
}

/// Parses a DNS name starting at `offset` (handles compression pointers safely with a hop limit).
/// Returns `(lowercase_name, next_offset_after_name_in_stream)`.
fn read_dns_name(dns: &[u8], start_offset: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut pos = start_offset;
    let mut end_pos: Option<usize> = None;
    let mut jumps = 0u8;

    loop {
        if pos >= dns.len() {
            return None;
        }
        let len_byte = dns[pos];
        if len_byte == 0 {
            let next = end_pos.unwrap_or(pos + 1);
            return Some((labels.join(".").to_ascii_lowercase(), next));
        }
        if (len_byte & 0xC0) == 0xC0 {
            // Compression pointer
            if pos + 1 >= dns.len() {
                return None;
            }
            jumps += 1;
            if jumps > 16 {
                return None;
            }
            if end_pos.is_none() {
                end_pos = Some(pos + 2);
            }
            let ptr = (((len_byte & 0x3F) as usize) << 8) | (dns[pos + 1] as usize);
            if ptr >= dns.len() {
                return None;
            }
            pos = ptr;
        } else if (len_byte & 0xC0) == 0 {
            let label_len = len_byte as usize;
            let label_start = pos + 1;
            let label_end = label_start.checked_add(label_len)?;
            if label_end > dns.len() {
                return None;
            }
            let label = std::str::from_utf8(&dns[label_start..label_end]).ok()?;
            labels.push(label.to_string());
            pos = label_end;
        } else {
            return None;
        }
    }
}

/// Skips a DNS name in-place and returns the offset immediately following it.
fn skip_dns_name(dns: &[u8], start_offset: usize) -> Option<usize> {
    let mut pos = start_offset;
    for _ in 0..128 {
        if pos >= dns.len() {
            return None;
        }
        let len_byte = dns[pos];
        if len_byte == 0 {
            return Some(pos + 1);
        }
        if (len_byte & 0xC0) == 0xC0 {
            if pos + 2 > dns.len() {
                return None;
            }
            return Some(pos + 2);
        }
        if (len_byte & 0xC0) != 0 {
            return None;
        }
        pos = pos.checked_add(1)?.checked_add(len_byte as usize)?;
    }
    None
}

/// Parses the first Question `(qname_lowercase, qtype)` from a DNS wire payload.
pub fn parse_dns_qname(dns_payload: &[u8]) -> Option<(String, u16)> {
    if dns_payload.len() < 12 {
        return None;
    }
    let qdcount = u16::from_be_bytes([dns_payload[4], dns_payload[5]]);
    if qdcount == 0 {
        return None;
    }
    let (qname, next_pos) = read_dns_name(dns_payload, 12)?;
    if qname.is_empty() || next_pos + 4 > dns_payload.len() {
        return None;
    }
    let qtype = u16::from_be_bytes([dns_payload[next_pos], dns_payload[next_pos + 1]]);
    Some((qname, qtype))
}

/// Extracts all A (IPv4) and AAAA (IPv6) IP addresses from the Answer section of a DNS response.
pub fn extract_dns_answer_ips(dns_payload: &[u8]) -> Vec<IpAddr> {
    let mut ips = Vec::new();
    if dns_payload.len() < 12 {
        return ips;
    }
    let qdcount = u16::from_be_bytes([dns_payload[4], dns_payload[5]]) as usize;
    let ancount = u16::from_be_bytes([dns_payload[6], dns_payload[7]]) as usize;
    let mut pos = 12usize;

    for _ in 0..qdcount {
        let Some(next) = skip_dns_name(dns_payload, pos) else {
            return ips;
        };
        if next + 4 > dns_payload.len() {
            return ips;
        }
        pos = next + 4;
    }

    for _ in 0..ancount {
        let Some(next) = skip_dns_name(dns_payload, pos) else {
            break;
        };
        if next + 10 > dns_payload.len() {
            break;
        }
        let rtype = u16::from_be_bytes([dns_payload[next], dns_payload[next + 1]]);
        let rdlength = u16::from_be_bytes([dns_payload[next + 8], dns_payload[next + 9]]) as usize;
        let rdata_start = next + 10;
        let Some(rdata_end) = rdata_start.checked_add(rdlength) else {
            break;
        };
        if rdata_end > dns_payload.len() {
            break;
        }

        if rtype == 1 && rdlength == 4 {
            let mut octets = [0u8; 4];
            octets.copy_from_slice(&dns_payload[rdata_start..rdata_end]);
            ips.push(IpAddr::V4(Ipv4Addr::from(octets)));
        } else if rtype == 28 && rdlength == 16 {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(&dns_payload[rdata_start..rdata_end]);
            ips.push(IpAddr::V6(Ipv6Addr::from(octets)));
        }

        pos = rdata_end;
    }

    ips
}

fn update_ip_lengths_and_zero_checksums(pkt: &mut [u8], ip: &IpHeaderInfo, tcp_offset: usize) {
    match *ip {
        IpHeaderInfo::V4 { .. } => {
            let total_len = pkt.len() as u16;
            pkt[2..4].copy_from_slice(&total_len.to_be_bytes());
            // Zero IPv4 header checksum
            pkt[10] = 0;
            pkt[11] = 0;
        }
        IpHeaderInfo::V6 { .. } => {
            let payload_len = pkt.len().saturating_sub(40) as u16;
            pkt[4..6].copy_from_slice(&payload_len.to_be_bytes());
        }
    }
    if tcp_offset + 18 <= pkt.len() {
        pkt[tcp_offset + 16] = 0;
        pkt[tcp_offset + 17] = 0;
    }
}

/// Splits a TCP packet's payload at `split_pos` bytes into two valid IP/TCP segments.
/// Updates IPv4 `total_len` / IPv6 `payload_len`, increments `seg2` TCP sequence number
/// by `split_pos as u32`, and zeroes checksums for `WinDivertHelperCalcChecksums`.
pub fn build_split_tcp_packets(orig_pkt: &[u8], split_pos: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    let ip = parse_ip_header(orig_pkt)?;
    let (tcp_offset, payload_offset, _, _, seq_num) = parse_tcp_bounds(orig_pkt, &ip)?;
    let pkt_end = ip.packet_end();
    let payload_len = pkt_end.checked_sub(payload_offset)?;

    if split_pos == 0 || split_pos >= payload_len {
        return None;
    }

    let mut seg1 = Vec::with_capacity(payload_offset + split_pos);
    seg1.extend_from_slice(&orig_pkt[..payload_offset + split_pos]);
    update_ip_lengths_and_zero_checksums(&mut seg1, &ip, tcp_offset);

    let seg2_payload_len = payload_len - split_pos;
    let mut seg2 = Vec::with_capacity(payload_offset + seg2_payload_len);
    seg2.extend_from_slice(&orig_pkt[..payload_offset]);
    seg2.extend_from_slice(&orig_pkt[payload_offset + split_pos..pkt_end]);
    let new_seq = seq_num.wrapping_add(split_pos as u32);
    seg2[tcp_offset + 4..tcp_offset + 8].copy_from_slice(&new_seq.to_be_bytes());
    update_ip_lengths_and_zero_checksums(&mut seg2, &ip, tcp_offset);

    Some((seg1, seg2))
}

/// Minimal valid TLS 1.2 ClientHello carrying SNI `www.w3.org` as a harmless decoy.
fn decoy_tls_client_hello() -> Vec<u8> {
    let sni = b"www.w3.org";
    let sni_len = sni.len() as u16;
    let sni_list_len = sni_len + 3;
    let sni_ext_len = sni_list_len + 2;

    let mut ext = Vec::new();
    ext.extend_from_slice(&0x0000u16.to_be_bytes()); // Extension: server_name
    ext.extend_from_slice(&sni_ext_len.to_be_bytes());
    ext.extend_from_slice(&sni_list_len.to_be_bytes());
    ext.push(0x00); // host_name
    ext.extend_from_slice(&sni_len.to_be_bytes());
    ext.extend_from_slice(sni);

    let mut body = Vec::new();
    body.extend_from_slice(&[0x03, 0x03]); // TLS 1.2
    body.extend_from_slice(&[0x42u8; 32]); // Random
    body.push(0x00); // Session ID len = 0
    body.extend_from_slice(&[0x00, 0x04, 0x13, 0x01, 0xC0, 0x2F]); // 2 cipher suites
    body.extend_from_slice(&[0x01, 0x00]); // Compression: null
    body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    body.extend_from_slice(&ext);

    let hs_len = body.len();
    let mut hs = Vec::with_capacity(4 + hs_len);
    hs.push(0x01); // ClientHello
    hs.push(((hs_len >> 16) & 0xFF) as u8);
    hs.push(((hs_len >> 8) & 0xFF) as u8);
    hs.push((hs_len & 0xFF) as u8);
    hs.extend_from_slice(&body);

    let mut record = Vec::with_capacity(5 + hs.len());
    record.push(0x16); // Handshake
    record.extend_from_slice(&[0x03, 0x01]); // Legacy TLS 1.0 record version
    record.extend_from_slice(&(hs.len() as u16).to_be_bytes());
    record.extend_from_slice(&hs);
    record
}

/// Clones the IP/TCP headers of `orig_pkt`, sets TTL/HopLimit to `fake_ttl`,
/// replaces the payload with a small decoy TLS ClientHello for `www.w3.org`,
/// and updates IP lengths & zeroes checksums.
pub fn build_fake_tcp_packet(orig_pkt: &[u8], fake_ttl: u8) -> Option<Vec<u8>> {
    let ip = parse_ip_header(orig_pkt)?;
    let (tcp_offset, payload_offset, _, _, _) = parse_tcp_bounds(orig_pkt, &ip)?;

    let decoy = decoy_tls_client_hello();
    let mut fake = Vec::with_capacity(payload_offset + decoy.len());
    fake.extend_from_slice(&orig_pkt[..payload_offset]);
    fake.extend_from_slice(&decoy);

    match ip {
        IpHeaderInfo::V4 { ttl_offset, .. } => {
            fake[ttl_offset] = fake_ttl;
        }
        IpHeaderInfo::V6 { hop_offset, .. } => {
            fake[hop_offset] = fake_ttl;
        }
    }

    update_ip_lengths_and_zero_checksums(&mut fake, &ip, tcp_offset);
    Some(fake)
}

/// Flips all 16 bits of the TCP checksum field so destination hosts drop the fake packet
/// even when the fake TTL is sufficient to reach them.
pub fn corrupt_tcp_checksum(pkt: &mut [u8]) {
    let Some(ip) = parse_ip_header(pkt) else {
        return;
    };
    let Some((tcp_offset, _, _, _, _)) = parse_tcp_bounds(pkt, &ip) else {
        return;
    };
    if tcp_offset + 18 <= pkt.len() {
        pkt[tcp_offset + 16] ^= 0xFF;
        pkt[tcp_offset + 17] ^= 0xFF;
    }
}

/// Changes the HTTP `Host:` header name at `host_header_offset` (relative to TCP payload) to `hOsT:`.
pub fn mix_http_host_case(pkt: &mut [u8], host_header_offset: usize) {
    let Some(ip) = parse_ip_header(pkt) else {
        return;
    };
    let Some((_, payload_offset, _, _, _)) = parse_tcp_bounds(pkt, &ip) else {
        return;
    };
    let Some(abs_offset) = payload_offset.checked_add(host_header_offset) else {
        return;
    };
    if abs_offset + 5 <= pkt.len() && pkt[abs_offset..abs_offset + 5].eq_ignore_ascii_case(b"host:")
    {
        pkt[abs_offset..abs_offset + 5].copy_from_slice(b"hOsT:");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_ipv4_tcp_packet(payload: &[u8], seq: u32) -> Vec<u8> {
        let total_len = (20 + 20 + payload.len()) as u16;
        let mut pkt = vec![0u8; total_len as usize];
        // IPv4 header
        pkt[0] = 0x45; // v4, ihl=5 (20 bytes)
        pkt[2..4].copy_from_slice(&total_len.to_be_bytes());
        pkt[8] = 64; // TTL
        pkt[9] = IP_PROTO_TCP;
        pkt[12..16].copy_from_slice(&[192, 168, 1, 10]);
        pkt[16..20].copy_from_slice(&[162, 159, 135, 232]);
        // TCP header
        pkt[20..22].copy_from_slice(&51234u16.to_be_bytes());
        pkt[22..24].copy_from_slice(&443u16.to_be_bytes());
        pkt[24..28].copy_from_slice(&seq.to_be_bytes());
        pkt[32] = 0x50; // data offset = 5 (20 bytes)
        pkt[33] = 0x18; // PSH + ACK
        pkt[40..].copy_from_slice(payload);
        pkt
    }

    fn build_ipv6_tcp_packet(payload: &[u8], seq: u32) -> Vec<u8> {
        let payload_len = (20 + payload.len()) as u16;
        let mut pkt = vec![0u8; 40 + payload_len as usize];
        pkt[0] = 0x60; // v6
        pkt[4..6].copy_from_slice(&payload_len.to_be_bytes());
        pkt[6] = IP_PROTO_TCP;
        pkt[7] = 64; // Hop Limit
        pkt[8..24].copy_from_slice(&[0x20, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        pkt[24..40].copy_from_slice(&[0x26, 0x06, 0x47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
        pkt[40..42].copy_from_slice(&51234u16.to_be_bytes());
        pkt[42..44].copy_from_slice(&443u16.to_be_bytes());
        pkt[44..48].copy_from_slice(&seq.to_be_bytes());
        pkt[52] = 0x50; // data offset = 20
        pkt[53] = 0x18;
        pkt[60..].copy_from_slice(payload);
        pkt
    }

    #[test]
    fn tls_sni_extraction_works() {
        let decoy = decoy_tls_client_hello();
        let (sni, offset) = extract_tls_sni(&decoy).expect("should extract SNI");
        assert_eq!(sni, "www.w3.org");
        assert_eq!(&decoy[offset..offset + sni.len()], b"www.w3.org");
    }

    #[test]
    fn malformed_tls_never_panics() {
        for len in 0..80 {
            let buf = vec![0x16u8; len];
            let _ = extract_tls_sni(&buf);
        }
        let mut truncated = decoy_tls_client_hello();
        while !truncated.is_empty() {
            truncated.pop();
            let _ = extract_tls_sni(&truncated);
        }
    }

    #[test]
    fn http_host_extraction_and_mix_case() {
        let req = b"GET /index.html HTTP/1.1\r\nUser-Agent: test\r\nHost: Discord.COM:80\r\n\r\n";
        let (host, offset) = extract_http_host(req).expect("should extract HTTP host");
        assert_eq!(host, "discord.com");
        assert_eq!(&req[offset..offset + 5], b"Host:");

        let mut pkt = build_ipv4_tcp_packet(req, 100);
        mix_http_host_case(&mut pkt, offset);
        assert_eq!(&pkt[40 + offset..40 + offset + 5], b"hOsT:");
    }

    #[test]
    fn dns_qname_and_answer_ip_parsing() {
        // Construct a minimal DNS response for discord.com -> 162.159.135.232
        let mut dns = vec![
            0x12, 0x34, // ID
            0x81, 0x80, // Flags: standard response
            0x00, 0x01, // QDCOUNT = 1
            0x00, 0x01, // ANCOUNT = 1
            0x00, 0x00, // NSCOUNT = 0
            0x00, 0x00, // ARCOUNT = 0
        ];
        // Question: discord.com (A, IN)
        dns.extend_from_slice(&[7]);
        dns.extend_from_slice(b"discord");
        dns.extend_from_slice(&[3]);
        dns.extend_from_slice(b"com");
        dns.push(0);
        dns.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
        // Answer: pointer to offset 12, A, IN, TTL=60, RDLENGTH=4, 162.159.135.232
        dns.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01, 0, 0, 0, 60, 0, 4]);
        dns.extend_from_slice(&[162, 159, 135, 232]);

        let (qname, qtype) = parse_dns_qname(&dns).expect("should parse QNAME");
        assert_eq!(qname, "discord.com");
        assert_eq!(qtype, 1);

        let ips = extract_dns_answer_ips(&dns);
        assert_eq!(ips, vec![IpAddr::V4(Ipv4Addr::new(162, 159, 135, 232))]);
    }

    #[test]
    fn ipv4_and_ipv6_tcp_splitting() {
        let payload = b"0123456789abcdef";
        let v4 = build_ipv4_tcp_packet(payload, 1000);
        let (s1, s2) = build_split_tcp_packets(&v4, 6).expect("v4 split");
        assert_eq!(s1.len(), 40 + 6);
        assert_eq!(s2.len(), 40 + 10);
        assert_eq!(&s1[40..], b"012345");
        assert_eq!(&s2[40..], b"6789abcdef");
        let seq2 = u32::from_be_bytes([s2[24], s2[25], s2[26], s2[27]]);
        assert_eq!(seq2, 1006);

        let v6 = build_ipv6_tcp_packet(payload, 5000);
        let (s1, s2) = build_split_tcp_packets(&v6, 4).expect("v6 split");
        assert_eq!(s1.len(), 60 + 4);
        assert_eq!(s2.len(), 60 + 12);
        assert_eq!(&s1[60..], b"0123");
        assert_eq!(&s2[60..], b"456789abcdef");
        let v6_seq2 = u32::from_be_bytes([s2[44], s2[45], s2[46], s2[47]]);
        assert_eq!(v6_seq2, 5004);
    }

    #[test]
    fn fake_packet_and_corrupt_checksum() {
        let v4 = build_ipv4_tcp_packet(b"hello world", 1234);
        let mut fake = build_fake_tcp_packet(&v4, 3).expect("fake pkt");
        assert_eq!(fake[8], 3);
        let before = u16::from_be_bytes([fake[36], fake[37]]);
        corrupt_tcp_checksum(&mut fake);
        let after = u16::from_be_bytes([fake[36], fake[37]]);
        assert_eq!(after, !before);
    }
}

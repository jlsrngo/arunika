use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const MDNS_TTL: u32 = 120;
const SERVICE_TYPE: &str = "_http._tcp.local";

pub fn is_loopback_host(hostname: &str) -> bool {
    matches!(
        hostname.trim().to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1" | "[::1]"
    )
}

pub fn mdns_domain() -> String {
    std::env::var("ARUNIKA_MDNS_DOMAIN")
        .ok()
        .map(|s| s.trim().trim_end_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "arunika.local".to_string())
}

pub fn local_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn encode_name(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() {
            continue;
        }
        let bytes = label.as_bytes();
        let len = bytes.len().min(63);
        out.push(len as u8);
        out.extend_from_slice(&bytes[..len]);
    }
    out.push(0);
    out
}

fn push_rr(out: &mut Vec<u8>, name: &str, rtype: u16, class: u16, ttl: u32, rdata: &[u8]) {
    out.extend_from_slice(&encode_name(name));
    out.extend_from_slice(&rtype.to_be_bytes());
    out.extend_from_slice(&class.to_be_bytes());
    out.extend_from_slice(&ttl.to_be_bytes());
    out.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    out.extend_from_slice(rdata);
}

fn append_records(
    out: &mut Vec<u8>,
    host: &str,
    port: u16,
    ip: [u8; 4],
    ttl: u32,
) -> u16 {
    let instance = format!("arunika-{}.{}", port, SERVICE_TYPE);
    let ptr = encode_name(&instance);
    push_rr(out, SERVICE_TYPE, 12, 1, ttl, &ptr);

    let mut srv = Vec::new();
    srv.extend_from_slice(&0u16.to_be_bytes());
    srv.extend_from_slice(&0u16.to_be_bytes());
    srv.extend_from_slice(&port.to_be_bytes());
    srv.extend_from_slice(&encode_name(host));
    push_rr(out, &instance, 33, 0x8001, ttl, &srv);

    let txt = [6u8, b'p', b'a', b't', b'h', b'=', b'/'];
    push_rr(out, &instance, 16, 0x8001, ttl, &txt);

    push_rr(out, host, 1, 0x8001, ttl, &ip);
    4
}

fn push_header(out: &mut Vec<u8>, id: u16, qdcount: u16, ancount: u16) {
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x8400u16.to_be_bytes());
    out.extend_from_slice(&qdcount.to_be_bytes());
    out.extend_from_slice(&ancount.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
}

pub fn build_announcement(host: &str, port: u16, ip: [u8; 4], ttl: u32) -> Vec<u8> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let mut out = Vec::with_capacity(256);
    push_header(&mut out, 0, 0, 4);
    append_records(&mut out, &host, port, ip, ttl);
    out
}

fn parse_first_question(pkt: &[u8]) -> Option<(String, usize)> {
    if pkt.len() < 12 {
        return None;
    }
    let qd = u16::from_be_bytes([pkt[4], pkt[5]]);
    if qd == 0 {
        return None;
    }
    let mut pos = 12;
    let mut labels = Vec::new();
    loop {
        if pos >= pkt.len() {
            return None;
        }
        let len = pkt[pos] as usize;
        if len == 0 {
            pos += 1;
            break;
        }
        if len & 0xC0 != 0 {
            return None;
        }
        pos += 1;
        if pos + len > pkt.len() {
            return None;
        }
        labels.push(String::from_utf8_lossy(&pkt[pos..pos + len]).to_string());
        pos += len;
    }
    let q_end = pos.checked_add(4)?;
    if q_end > pkt.len() {
        return None;
    }
    Some((labels.join(".").to_ascii_lowercase(), q_end))
}

pub fn build_query_response(
    query: &[u8],
    host: &str,
    port: u16,
    ip: [u8; 4],
    ttl: u32,
) -> Option<Vec<u8>> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let (qname, q_end) = parse_first_question(query)?;
    let instance = format!("arunika-{}.{}", port, SERVICE_TYPE);
    let relevant = qname == host
        || qname == SERVICE_TYPE
        || qname == instance
        || qname == "_services._dns-sd._udp.local";
    if !relevant {
        return None;
    }
    let id = u16::from_be_bytes([query[0], query[1]]);
    let mut out = Vec::with_capacity(256);
    push_header(&mut out, id, 1, 4);
    out.extend_from_slice(&query[12..q_end]);
    append_records(&mut out, &host, port, ip, ttl);
    Some(out)
}

pub fn spawn_mdns_advertiser(port: u16, hostname: &str) {
    if is_loopback_host(hostname) {
        return;
    }
    if std::env::var("ARUNIKA_MDNS").map(|v| v == "0" || v.eq_ignore_ascii_case("false")).unwrap_or(false) {
        return;
    }
    let domain = mdns_domain();
    let hostname = hostname.to_string();
    tokio::spawn(async move {
        if let Err(e) = run_advertiser(domain, port, &hostname).await {
            eprintln!("[arunika-engine] mDNS advertisement skipped: {}", e);
        }
    });
}

async fn run_advertiser(domain: String, port: u16, hostname: &str) -> Result<(), String> {
    let ip = hostname
        .trim()
        .parse::<Ipv4Addr>()
        .ok()
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .or_else(local_ipv4)
        .ok_or_else(|| "no LAN IPv4 address available".to_string())?;
    let ip_bytes = ip.octets();

    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )
    .map_err(|e| e.to_string())?;
    socket.set_reuse_address(true).map_err(|e| e.to_string())?;
    socket
        .set_multicast_ttl_v4(255)
        .map_err(|e| e.to_string())?;
    let bind_addr: SocketAddr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT).into();
    socket.bind(&bind_addr.into()).map_err(|e| e.to_string())?;
    socket
        .join_multicast_v4(&MDNS_GROUP, &Ipv4Addr::UNSPECIFIED)
        .map_err(|e| e.to_string())?;
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
    let std_sock: UdpSocket = socket.into();
    let sock = tokio::net::UdpSocket::from_std(std_sock).map_err(|e| e.to_string())?;
    let sock = Arc::new(sock);
    let target: SocketAddr = SocketAddrV4::new(MDNS_GROUP, MDNS_PORT).into();
    let announce = build_announcement(&domain, port, ip_bytes, MDNS_TTL);
    let _ = sock.send_to(&announce, target).await;
    let _ = sock.send_to(&announce, target).await;

    let mut buf = [0u8; 1500];
    let mut ticker = tokio::time::interval(Duration::from_secs(60));
    ticker.tick().await;
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let _ = sock.send_to(&announce, target).await;
            }
            recv = sock.recv_from(&mut buf) => {
                if let Ok((len, src)) = recv {
                    if let Some(resp) = build_query_response(&buf[..len], &domain, port, ip_bytes, MDNS_TTL) {
                        let dst = if src.port() != MDNS_PORT { src } else { target };
                        let _ = sock.send_to(&resp, dst).await;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query_for(name: &str, qtype: u16, id: u16) -> Vec<u8> {
        let mut pkt = Vec::new();
        pkt.extend_from_slice(&id.to_be_bytes());
        pkt.extend_from_slice(&0u16.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&0u16.to_be_bytes());
        pkt.extend_from_slice(&0u16.to_be_bytes());
        pkt.extend_from_slice(&0u16.to_be_bytes());
        pkt.extend_from_slice(&encode_name(name));
        pkt.extend_from_slice(&qtype.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt
    }

    #[test]
    fn test_mdns_announcement_records_and_query_matching() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("localhost"));
        assert!(!is_loopback_host("0.0.0.0"));
        assert!(!is_loopback_host("192.168.1.10"));

        let announce = build_announcement("arunika.local", 4096, [192, 168, 1, 10], MDNS_TTL);
        let ancount = u16::from_be_bytes([announce[6], announce[7]]);
        assert_eq!(ancount, 4);
        let text = String::from_utf8_lossy(&announce);
        assert!(text.contains("_http"));
        assert!(text.contains("_tcp"));
        assert!(text.contains("arunika-4096"));
        assert!(text.contains("path=/"));

        let host_query = query_for("arunika.local", 1, 0);
        let resp = build_query_response(&host_query, "arunika.local", 4096, [10, 0, 0, 5], MDNS_TTL)
            .expect("host query should be answered");
        assert_eq!(u16::from_be_bytes([resp[6], resp[7]]), 4);
        assert!(resp.windows(4).any(|w| w == [10, 0, 0, 5]));

        let legacy_query = query_for("arunika.local", 1, 0x1234);
        let legacy_resp = build_query_response(&legacy_query, "arunika.local", 4096, [10, 0, 0, 5], MDNS_TTL)
            .unwrap();
        assert_eq!(u16::from_be_bytes([legacy_resp[0], legacy_resp[1]]), 0x1234);

        let svc_query = query_for("_http._tcp.local", 12, 0);
        assert!(build_query_response(&svc_query, "arunika.local", 4096, [10, 0, 0, 5], MDNS_TTL).is_some());

        let other_query = query_for("printer.local", 1, 0);
        assert!(build_query_response(&other_query, "arunika.local", 4096, [10, 0, 0, 5], MDNS_TTL).is_none());
    }
}

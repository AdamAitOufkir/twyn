//! LAN helpers: local addresses, mDNS advertise/browse, racing TCP dials.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::net::TcpStream;

use crate::identity::DeviceId;

pub const SERVICE_TYPE: &str = "_tandem._tcp.local.";

/// Non-loopback IPv4 addresses of this machine with `port`, for the QR code.
pub fn local_addrs(port: u16) -> Vec<SocketAddr> {
    let ifaces: Vec<(String, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) if !ip.is_link_local() => Some((i.name.clone(), ip)),
            _ => None,
        })
        .collect();
    rank_addrs(ifaces, primary_ipv4(), port)
}

/// The address this machine uses for its default route: the real network, not
/// a virtual adapter. Connecting a UDP socket only picks a route; nothing is sent.
fn primary_ipv4() -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:53").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Best first, at most 4 (the QR code has room for a few). A PC with WSL,
/// Hyper-V, VirtualBox or Docker has several virtual adapters a phone can never
/// reach; they must not push the real network off the list.
fn rank_addrs(ifaces: Vec<(String, Ipv4Addr)>, primary: Option<Ipv4Addr>, port: u16) -> Vec<SocketAddr> {
    const VIRTUAL: [&str; 7] = ["vethernet", "wsl", "hyper-v", "virtualbox", "vmware", "docker", "vbox"];
    let mut v: Vec<(u8, Ipv4Addr)> = ifaces
        .into_iter()
        .map(|(name, ip)| {
            let name = name.to_lowercase();
            let o = ip.octets();
            let rank = if Some(ip) == primary {
                0
            } else if VIRTUAL.iter().any(|k| name.contains(k)) {
                5
            } else if o[0] == 192 && o[1] == 168 {
                1
            } else if o[0] == 10 {
                2
            } else if ip.is_private() {
                3
            } else {
                4
            };
            (rank, ip)
        })
        .collect();
    // A phone can never reach a virtual adapter: keep one only if there is nothing else.
    if v.iter().any(|(rank, _)| *rank < 5) {
        v.retain(|(rank, _)| *rank < 5);
    }
    v.sort_by_key(|(rank, _)| *rank);
    v.dedup_by_key(|(_, ip)| *ip);
    v.into_iter().take(4).map(|(_, ip)| SocketAddr::new(IpAddr::V4(ip), port)).collect()
}


/// Advertise this hub. Keep the returned daemon alive; mdns-sd follows interface changes.
pub fn advertise(me: DeviceId, name: &str, port: u16) -> Option<ServiceDaemon> {
    let daemon = ServiceDaemon::new().ok()?;
    let hex = me.to_hex();
    let instance = format!("tandem-{}", &hex[..8]);
    let host = format!("{instance}.local.");
    let props = [("id", hex.as_str()), ("name", name)];
    let info = ServiceInfo::new(SERVICE_TYPE, &instance, &host, (), port, &props[..]).ok()?.enable_addr_auto();
    daemon.register(info).ok()?;
    Some(daemon)
}

/// Look for a specific hub on the LAN for up to `wait`. Blocking: call from spawn_blocking.
pub fn browse_for(peer: DeviceId, wait: Duration) -> Vec<SocketAddr> {
    let Ok(daemon) = ServiceDaemon::new() else { return vec![] };
    let Ok(rx) = daemon.browse(SERVICE_TYPE) else { return vec![] };
    let want = peer.to_hex();
    let deadline = std::time::Instant::now() + wait;
    let mut found = Vec::new();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(s)) if s.get_property_val_str("id") == Some(want.as_str()) => {
                let port = s.get_port();
                found.extend(s.get_addresses_v4().into_iter().map(|ip| SocketAddr::new(IpAddr::V4(ip), port)));
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    found
}

/// Dial all candidates at once; the first to connect wins.
pub async fn race_connect(cands: Vec<SocketAddr>, timeout: Duration) -> Option<(TcpStream, SocketAddr)> {
    let mut seen = HashSet::new();
    let mut set = tokio::task::JoinSet::new();
    for a in cands.into_iter().filter(|a| seen.insert(*a)) {
        set.spawn(async move {
            let s = tokio::time::timeout(timeout, TcpStream::connect(a)).await.ok()?.ok()?;
            s.set_nodelay(true).ok()?;
            Some((s, a))
        });
    }
    while let Some(r) = set.join_next().await {
        if let Ok(Some(hit)) = r {
            return Some(hit);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_network_comes_first_and_virtual_adapters_last() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        // The adapters of a real Windows PC, in the order Windows listed them.
        let ifaces = vec![
            ("vEthernet (WSL (Hyper-V firewall))".to_string(), ip("172.20.96.1")),
            ("vEthernet (Default Switch)".to_string(), ip("172.23.208.1")),
            ("Local Area Connection* 10".to_string(), ip("192.168.137.1")),
            ("Ethernet".to_string(), ip("192.168.56.1")),
            ("Wi-Fi".to_string(), ip("192.168.1.15")),
        ];
        let got = rank_addrs(ifaces.clone(), Some(ip("192.168.1.15")), 47800);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], "192.168.1.15:47800".parse().unwrap());
        assert!(!got.iter().any(|a| a.ip().to_string().starts_with("172.2")));

        // Without a default route, the home range still beats the virtual adapters.
        let got = rank_addrs(ifaces, None, 47800);
        assert!(got.contains(&"192.168.1.15:47800".parse().unwrap()));
    }
}

//! LAN helpers: local addresses, mDNS advertise/browse, racing TCP dials.

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::net::TcpStream;

use crate::identity::DeviceId;

pub const SERVICE_TYPE: &str = "_tandem._tcp.local.";

/// Non-loopback IPv4 addresses of this machine with `port`, for the QR code.
pub fn local_addrs(port: u16) -> Vec<SocketAddr> {
    let mut v: Vec<SocketAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) if !ip.is_link_local() => Some(SocketAddr::new(IpAddr::V4(ip), port)),
            _ => None,
        })
        .collect();
    // Private ranges first: they are the likely home network.
    v.sort_by_key(|a| match a.ip() {
        IpAddr::V4(ip) if ip.is_private() => 0,
        _ => 1,
    });
    v.truncate(4);
    v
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

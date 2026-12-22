//! Pick a mesh address that another machine can dial.
//!
//! Invite join URIs must not advertise loopback or unspecified binds unless the
//! operator explicitly asked for a same-machine (local-only) invite.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

/// Why a cross-machine invite cannot be minted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdvertiseError {
    /// Mesh listener is off.
    Unbound,
    /// Mesh is bound to loopback only.
    LoopbackOnly(SocketAddr),
    /// Bind is unspecified (`0.0.0.0` / `::`) and no LAN/routable host IP was found.
    NoRoutableIp(SocketAddr),
}

impl AdvertiseError {
    pub fn message(&self) -> String {
        match self {
            Self::Unbound => {
                "Mesh is not bound. Bind the mesh to a reachable address before minting a \
                 cross-machine invite (Host → Mesh bind or POST /v1/admin/mesh/bind). \
                 Use 0.0.0.0:<port> or this host's LAN IP — not 127.0.0.1 / ::1. \
                 For a same-machine invite, bind loopback and set local_only: true."
                    .into()
            }
            Self::LoopbackOnly(addr) => format!(
                "Mesh is bound to loopback ({addr}), which other machines cannot reach \
                 (connection refused). Rebind the mesh to 0.0.0.0:<port> or this host's LAN IP, \
                 then mint again. For a same-machine invite only, set local_only: true \
                 (or check Local-only invite in the operator UI)."
            ),
            Self::NoRoutableIp(addr) => format!(
                "Mesh is bound to {addr}, but this host has no LAN or routable IP to put in the \
                 invite. Bind the mesh to a specific reachable IP of this machine \
                 (for example 192.168.x.x:<port>) instead of 0.0.0.0 / ::."
            ),
        }
    }
}

/// Resolve the host:port that joiners should dial.
///
/// - Prefer a non-loopback listen address when the mesh is bound to a specific IP.
/// - If the listen address is unspecified (`0.0.0.0` / `::`), substitute a LAN/routable
///   IP of this host and keep the mesh port.
/// - Loopback or unbound: error unless `local_only` is set (then advertise loopback).
pub fn advertise_mesh_addr(
    bind: Option<SocketAddr>,
    local_only: bool,
) -> Result<SocketAddr, AdvertiseError> {
    advertise_with_host_ip(bind, local_only, detect_host_ip)
}

pub(crate) fn advertise_with_host_ip(
    bind: Option<SocketAddr>,
    local_only: bool,
    detect: impl Fn(bool) -> Option<IpAddr>,
) -> Result<SocketAddr, AdvertiseError> {
    let Some(bind) = bind else {
        return Err(AdvertiseError::Unbound);
    };

    if local_only {
        return Ok(loopback_for(bind));
    }

    let ip = bind.ip();
    if ip.is_loopback() {
        return Err(AdvertiseError::LoopbackOnly(bind));
    }
    if ip.is_unspecified() {
        let prefer_v6 = ip.is_ipv6();
        let host = detect(prefer_v6).ok_or(AdvertiseError::NoRoutableIp(bind))?;
        if host.is_loopback() || host.is_unspecified() {
            return Err(AdvertiseError::NoRoutableIp(bind));
        }
        return Ok(SocketAddr::new(host, bind.port()));
    }
    Ok(bind)
}

fn loopback_for(bind: SocketAddr) -> SocketAddr {
    match bind {
        SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::LOCALHOST, bind.port())),
        SocketAddr::V6(v6) if v6.ip().to_ipv4_mapped().is_some() => {
            SocketAddr::from((Ipv4Addr::LOCALHOST, bind.port()))
        }
        SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::LOCALHOST, bind.port())),
    }
}

/// Best-effort LAN / default-route address of this host (no extra crates).
pub fn detect_host_ip(prefer_v6: bool) -> Option<IpAddr> {
    if prefer_v6 {
        probe_udp(
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
            "[2001:4860:4860::8888]:53",
        )
        .or_else(|| probe_ipv4())
    } else {
        probe_ipv4().or_else(|| {
            probe_udp(
                SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
                "[2001:4860:4860::8888]:53",
            )
        })
    }
}

fn probe_ipv4() -> Option<IpAddr> {
    const DESTS: &[&str] = &["1.1.1.1:443", "8.8.8.8:53", "192.168.1.1:9", "10.0.0.1:9"];
    for dest in DESTS {
        if let Some(ip) = probe_udp(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)), dest) {
            return Some(ip);
        }
    }
    None
}

fn probe_udp(bind: SocketAddr, dest: &str) -> Option<IpAddr> {
    let dest: SocketAddr = dest.parse().ok()?;
    let sock = UdpSocket::bind(bind).ok()?;
    sock.connect(dest).ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip)
    }
}

/// True when a dial address is loopback, unspecified, or the hostname localhost.
pub fn is_non_routable_advertise(addr: &str) -> bool {
    let trimmed = addr.trim();
    if trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        return sock.ip().is_loopback() || sock.ip().is_unspecified();
    }
    let host = trimmed
        .rsplit_once(':')
        .map(|(h, _)| h.trim_matches(|c| c == '[' || c == ']'))
        .unwrap_or(trimmed);
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0"
        || host == "::"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(ip: IpAddr) -> impl Fn(bool) -> Option<IpAddr> {
        move |_| Some(ip)
    }

    fn none() -> impl Fn(bool) -> Option<IpAddr> {
        |_| None
    }

    #[test]
    fn prefers_specific_non_loopback_bind() {
        let bind: SocketAddr = "192.168.10.4:9100".parse().unwrap();
        let got = advertise_with_host_ip(Some(bind), false, none()).unwrap();
        assert_eq!(got, bind);
    }

    #[test]
    fn unspecified_bind_uses_lan_ip_not_zero() {
        let bind: SocketAddr = "0.0.0.0:9100".parse().unwrap();
        let lan: IpAddr = "192.168.10.4".parse().unwrap();
        let got = advertise_with_host_ip(Some(bind), false, fixed(lan)).unwrap();
        assert_eq!(got, "192.168.10.4:9100".parse().unwrap());
        assert!(!got.ip().is_unspecified());
        assert!(!got.ip().is_loopback());
    }

    #[test]
    fn ipv6_unspecified_uses_detected_host() {
        let bind: SocketAddr = "[::]:9100".parse().unwrap();
        let host: IpAddr = "2001:db8::5".parse().unwrap();
        let got = advertise_with_host_ip(Some(bind), false, fixed(host)).unwrap();
        assert_eq!(got, "[2001:db8::5]:9100".parse().unwrap());
    }

    #[test]
    fn loopback_refused_unless_local_only() {
        let bind: SocketAddr = "127.0.0.1:9797".parse().unwrap();
        let err = advertise_with_host_ip(Some(bind), false, none()).unwrap_err();
        assert_eq!(err, AdvertiseError::LoopbackOnly(bind));
        assert!(err.message().contains("local_only"));

        let local = advertise_with_host_ip(Some(bind), true, none()).unwrap();
        assert_eq!(local, bind);
    }

    #[test]
    fn ipv6_loopback_refused_unless_local_only() {
        let bind: SocketAddr = "[::1]:9797".parse().unwrap();
        assert!(advertise_with_host_ip(Some(bind), false, none()).is_err());
        let local = advertise_with_host_ip(Some(bind), true, none()).unwrap();
        assert_eq!(local.ip(), IpAddr::V6(Ipv6Addr::LOCALHOST));
        assert_eq!(local.port(), 9797);
    }

    #[test]
    fn unbound_is_error() {
        let err = advertise_with_host_ip(None, false, none()).unwrap_err();
        assert_eq!(err, AdvertiseError::Unbound);
        assert!(err.message().contains("Mesh is not bound"));
        let err_local = advertise_with_host_ip(None, true, none()).unwrap_err();
        assert_eq!(err_local, AdvertiseError::Unbound);
    }

    #[test]
    fn unspecified_without_host_ip_errors() {
        let bind: SocketAddr = "0.0.0.0:9100".parse().unwrap();
        let err = advertise_with_host_ip(Some(bind), false, none()).unwrap_err();
        assert_eq!(err, AdvertiseError::NoRoutableIp(bind));
    }

    #[test]
    fn local_only_unspecified_advertises_loopback() {
        let bind: SocketAddr = "0.0.0.0:9100".parse().unwrap();
        let got = advertise_with_host_ip(Some(bind), true, none()).unwrap();
        assert_eq!(got, "127.0.0.1:9100".parse().unwrap());
    }

    #[test]
    fn non_routable_helper() {
        assert!(is_non_routable_advertise("127.0.0.1:9797"));
        assert!(is_non_routable_advertise("[::1]:9797"));
        assert!(is_non_routable_advertise("0.0.0.0:9100"));
        assert!(is_non_routable_advertise("localhost:9797"));
        assert!(!is_non_routable_advertise("192.168.1.10:9100"));
    }
}

//! Mọi kết nối ra ngoài đi qua `NetGate`. Mặc định không có kết nối nào:
//! chỉ thao tác tải do người dùng xác nhận mới xin được client.

use gfw_core::{Error, Result};
use reqwest::{Client, Url, dns, redirect};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct NetGate {
    offline: AtomicBool,
    /// Chỉ bật được qua feature `test-util`, để test tải file với máy chủ loopback.
    loopback_http: bool,
}

impl NetGate {
    pub fn new(offline: bool) -> Self {
        Self { offline: AtomicBool::new(offline), loopback_http: false }
    }

    #[cfg(feature = "test-util")]
    pub fn loopback_for_tests() -> Self {
        Self { offline: AtomicBool::new(false), loopback_http: true }
    }

    pub fn set_offline(&self, on: bool) {
        self.offline.store(on, Ordering::SeqCst);
    }

    pub fn is_offline(&self) -> bool {
        self.offline.load(Ordering::SeqCst)
    }

    /// Cấp client chỉ nói chuyện được với `hosts` (khớp chính xác, hoặc `.miền` cho tên miền con).
    pub fn client(&self, url: &str, hosts: &[String]) -> Result<(Client, Url)> {
        if self.is_offline() {
            return Err(Error::Offline);
        }
        let url = Url::parse(url).map_err(|e| Error::Network(e.to_string()))?;
        let loopback = self.loopback_http;
        check_url(&url, hosts, loopback)?;

        let allowed = hosts.to_vec();
        let mut builder = Client::builder()
            .user_agent("GearoForWork")
            // Proxy sẽ tự phân giải tên miền, làm bước kiểm tra IP bên dưới mất tác dụng.
            .no_proxy()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .redirect(redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() > 5 {
                    return attempt.error("too many redirects");
                }
                match check_url(attempt.url(), &allowed, loopback) {
                    Ok(()) => attempt.follow(),
                    Err(e) => attempt.error(e),
                }
            }));
        if !loopback {
            builder = builder.https_only(true).dns_resolver(Arc::new(PublicOnly));
        }
        let client = builder.build().map_err(|e| Error::Network(e.to_string()))?;
        Ok((client, url))
    }
}

fn check_url(url: &Url, hosts: &[String], loopback: bool) -> Result<()> {
    let host = url.host_str().unwrap_or_default();
    if loopback && host == "127.0.0.1" {
        return Ok(());
    }
    let named = matches!(url.host(), Some(url::Host::Domain(_)));
    let allowed = hosts.iter().any(|h| match h.strip_prefix('.') {
        Some(parent) => host.strip_suffix(parent).is_some_and(|rest| rest.ends_with('.')),
        None => host == h,
    });
    let plain = url.username().is_empty() && url.password().is_none();
    if url.scheme() == "https" && url.port_or_known_default() == Some(443) && named && allowed && plain {
        Ok(())
    } else {
        Err(Error::HostNotAllowed(format!("{}://{host}", url.scheme())))
    }
}

/// Phân giải DNS rồi loại địa chỉ nội bộ. reqwest kết nối đúng các địa chỉ trả về ở đây,
/// nên DNS rebinding không đổi được đích sau khi kiểm tra.
struct PublicOnly;

impl dns::Resolve for PublicOnly {
    fn resolve(&self, name: dns::Name) -> dns::Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.filter(|a| is_public(a.ip())).collect();
            if addrs.is_empty() {
                return Err(format!("{} has no public address", name.as_str()).into());
            }
            Ok(Box::new(addrs.into_iter()) as dns::Addrs)
        })
    }
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 127
        || a == 10
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 169 && b == 254)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let tail = Ipv4Addr::from((u32::from(s[6]) << 16) | u32::from(s[7]));
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    // NAT64: địa chỉ IPv4 thật nằm ở 32 bit cuối.
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return public_v4(tail);
    }
    // Chỉ nhận dải unicast toàn cầu 2000::/3, trừ 6to4, Teredo và dải tài liệu.
    (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_addresses_are_rejected() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::",
            "2001:db8::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "172.32.0.1", "2606:4700::1111", "64:ff9b::101:101"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn only_listed_https_hosts_pass() {
        let hosts = vec!["huggingface.co".to_string(), ".hf.co".to_string()];
        let ok = |u: &str| check_url(&Url::parse(u).unwrap(), &hosts, false).is_ok();
        assert!(ok("https://huggingface.co/x"));
        assert!(ok("https://cas-bridge.xethub.hf.co/x"));
        for bad in [
            "http://huggingface.co/x",
            "https://evil-huggingface.co/",
            "https://huggingface.co.evil.com/",
            "https://evilhf.co/",
            "https://hf.co/",
            "https://huggingface.co:8443/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://user:pw@huggingface.co/",
            "file:///etc/passwd",
        ] {
            assert!(!ok(bad), "{bad}");
        }
    }

    #[test]
    fn offline_lock_refuses_a_client() {
        let gate = NetGate::new(true);
        let hosts = ["huggingface.co".to_string()];
        assert!(matches!(gate.client("https://huggingface.co/", &hosts), Err(Error::Offline)));
        gate.set_offline(false);
        assert!(gate.client("https://huggingface.co/", &hosts).is_ok());
    }
}

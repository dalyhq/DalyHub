//! Запросы по адресам, которые прислал клиент: только наружу. Иначе через Хаб можно было бы ходить по домашней сети.

use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use anyhow::{Context, ensure};
use reqwest::{Client, redirect::Policy};
use url::{Host, Url};

/// Виден ли адрес всем, а не только дома.
pub fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            let shared = a == 100 && (64..128).contains(&b);
            let special = a == 0 || a >= 224 || (a == 192 && b == 0) || (a == 198 && (18..20).contains(&b));
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_documentation() || shared || special)
        }
        // Обычные адреса IPv6 лежат в 2000::/3, документация — в 2001:db8::/32
        IpAddr::V6(ip) => {
            let s = ip.segments();
            s[0] & 0xe000 == 0x2000 && !(s[0] == 0x2001 && s[1] == 0x0db8) && s[0] != 0x2002
        }
    }
}

/// Клиент, который пойдёт только на проверенные адреса этого имени: второй ответ DNS уже ничего не изменит.
pub async fn outside(url: &Url, timeout: Duration) -> anyhow::Result<Client> {
    ensure!(url.scheme() == "https" && url.username().is_empty() && url.password().is_none(), "only plain https addresses are allowed");
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = match url.host().context("no host")? {
        Host::Ipv4(ip) => vec![(ip, port).into()],
        Host::Ipv6(ip) => vec![(ip, port).into()],
        Host::Domain(name) => tokio::net::lookup_host((name, port)).await?.collect(),
    };
    ensure!(!addrs.is_empty() && addrs.iter().all(|a| public(a.ip())), "the address leads into a private network");
    let host = url.host_str().unwrap_or_default();
    Ok(Client::builder().redirect(Policy::none()).timeout(timeout).resolve_to_addrs(host, &addrs).build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_addresses_are_not_public() {
        for home in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.20.0.2",
            "169.254.1.1",
            "100.100.1.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(!public(home.parse().unwrap()), "{home}");
        }
        for outside in ["1.1.1.1", "8.8.8.8", "2606:4700::1111"] {
            assert!(public(outside.parse().unwrap()), "{outside}");
        }
    }
}

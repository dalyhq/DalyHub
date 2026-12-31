use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::error::{AppError, AppResult};

/// Кого считаем: адрес клиента или запись в базе (человек, приложение).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    Ip(IpAddr),
    Id(Uuid),
}
impl From<IpAddr> for Who {
    fn from(ip: IpAddr) -> Self {
        // У одного дома — целая сеть IPv6 /64: перебор адресов внутри неё не должен обходить предел
        Self::Ip(match ip {
            IpAddr::V6(v6) if v6.to_ipv4_mapped().is_none() => {
                let mut s = v6.segments();
                s[4..].fill(0);
                IpAddr::V6(s.into())
            }
            ip => ip,
        })
    }
}
impl From<Uuid> for Who {
    fn from(id: Uuid) -> Self {
        Self::Id(id)
    }
}

pub const MINUTE: Duration = Duration::from_secs(60);
pub const HOUR: Duration = Duration::from_secs(3600);

/// Счётчики с фиксированным окном в памяти: Хаб — один процесс.
#[derive(Default)]
pub struct RateLimiter(Mutex<HashMap<(&'static str, Who), (Instant, u32)>>);

impl RateLimiter {
    pub fn allows(&self, what: &'static str, who: impl Into<Who>, max: u32, window: Duration) -> bool {
        let now = Instant::now();
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 20_000 {
            map.retain(|_, (start, _)| now.duration_since(*start) < HOUR);
        }
        let entry = map.entry((what, who.into())).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= max
    }
    pub fn check(&self, what: &'static str, who: impl Into<Who>, max: u32, window: Duration) -> AppResult<()> {
        if self.allows(what, who, max, window) { Ok(()) } else { Err(AppError::TooMany) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_is_per_client() {
        let rl = RateLimiter::default();
        let (a, b): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        assert!((0..3).all(|_| rl.allows("t", a, 3, MINUTE)) && !rl.allows("t", a, 3, MINUTE));
        assert!(rl.allows("t", b, 3, MINUTE) && rl.allows("другое", a, 3, MINUTE));
        let (home, neighbour): (IpAddr, IpAddr) = ("2001:db8:1:2::1".parse().unwrap(), "2001:db8:1:2:ffff::9".parse().unwrap());
        assert!(rl.allows("v6", home, 1, MINUTE) && !rl.allows("v6", neighbour, 1, MINUTE));
    }
}

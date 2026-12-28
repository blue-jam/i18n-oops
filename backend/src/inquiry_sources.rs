//! Per-source inquiry intake, kept in memory so that no address is stored.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use crate::api_policy;

const WINDOW: Duration = Duration::from_secs(3600);

/// Facts about one HTTP request that limit what it may send.
pub struct Sender {
    source: Option<IpAddr>,
    used: AtomicBool,
}

impl Sender {
    pub fn new(address: Option<&str>) -> Self {
        Self {
            source: address.and_then(parse_address).map(network),
            used: AtomicBool::new(false),
        }
    }
}

/// Reads the address forms that proxies write: bare, bracketed IPv6, or with a port.
fn parse_address(value: &str) -> Option<IpAddr> {
    let value = value.trim();
    let bracketed = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'));
    let address = bracketed
        .unwrap_or(value)
        .parse()
        .ok()
        .or_else(|| value.parse::<SocketAddr>().ok().map(|socket| socket.ip()));
    if address.is_none() {
        // The value itself stays out of the log, since no address is stored.
        tracing::warn!(
            "Ignoring an unreadable client address; no per-source inquiry limit applies"
        );
    }
    address
}

/// One IPv6 subscriber can hold many /64 networks, often a whole /48, so a /48 counts as one source.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & (u128::MAX << 80))),
    }
}

#[derive(Default)]
pub struct InquirySources(Mutex<HashMap<IpAddr, Vec<Instant>>>);

impl InquirySources {
    fn entries(&self) -> MutexGuard<'_, HashMap<IpAddr, Vec<Instant>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the request's single inquiry and one of its source's hourly slots.
    pub fn reserve(&self, sender: &Sender) -> Option<Reservation<'_>> {
        if sender.used.swap(true, Ordering::Relaxed) {
            return None;
        }
        let at = Instant::now();
        if let Some(source) = sender.source {
            let mut entries = self.entries();
            entries.retain(|_, times| {
                times.retain(|time| at.duration_since(*time) < WINDOW);
                !times.is_empty()
            });
            let times = entries.entry(source).or_default();
            if !api_policy::can_accept_from_source(times.len()) {
                return None;
            }
            times.push(at);
        }
        Some(Reservation {
            sources: self,
            slot: sender.source.map(|source| (source, at)),
        })
    }
}

/// Returns the source's slot unless the inquiry was stored.
pub struct Reservation<'a> {
    sources: &'a InquirySources,
    slot: Option<(IpAddr, Instant)>,
}

impl Reservation<'_> {
    pub fn keep(mut self) {
        self.slot = None;
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if let Some((source, at)) = self.slot
            && let Some(times) = self.sources.entries().get_mut(&source)
            && let Some(index) = times.iter().position(|time| *time == at)
        {
            times.swap_remove(index);
        }
    }
}

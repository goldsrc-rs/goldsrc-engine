//! Rate-limiting [`NetworkThreatFilter`] implementation for UDP packet ingestion.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use goldsrc_engine_api::{NetworkThreatFilter, ThreatVerdict};

const BUCKET_SLOTS: usize = 128;
const MAX_BANNED_IPS: usize = 64;

#[derive(Debug, Clone, Copy)]
struct RateBucket {
    ip: u32,
    window_start: Instant,
    count: u32,
    occupied: bool,
}

#[derive(Debug)]
struct FilterState {
    buckets: [RateBucket; BUCKET_SLOTS],
    banned: [[u8; 4]; MAX_BANNED_IPS],
    banned_len: usize,
}

impl FilterState {
    fn new(now: Instant) -> Self {
        Self {
            buckets: [RateBucket {
                ip: 0,
                window_start: now,
                count: 0,
                occupied: false,
            }; BUCKET_SLOTS],
            banned: [[0; 4]; MAX_BANNED_IPS],
            banned_len: 0,
        }
    }
}

/// Zero-allocation fixed-table per-IP rate limiter and blocklist implementing [`NetworkThreatFilter`].
#[derive(Debug)]
pub struct RateLimitingThreatFilter {
    max_packets_per_window: u32,
    window: Duration,
    max_packet_bytes: usize,
    state: Mutex<FilterState>,
}

impl Default for RateLimitingThreatFilter {
    fn default() -> Self {
        Self::new(256, Duration::from_secs(1), 4096)
    }
}

impl RateLimitingThreatFilter {
    /// Creates a new [`RateLimitingThreatFilter`].
    #[must_use]
    pub fn new(max_packets_per_window: u32, window: Duration, max_packet_bytes: usize) -> Self {
        Self {
            max_packets_per_window,
            window,
            max_packet_bytes,
            state: Mutex::new(FilterState::new(Instant::now())),
        }
    }

    /// Adds an IPv4 address to the static blocklist.
    pub fn ban_ip(&self, ipv4: [u8; 4]) {
        if let Ok(mut state) = self.state.lock()
            && !state.banned[..state.banned_len].contains(&ipv4)
            && state.banned_len < MAX_BANNED_IPS
        {
            let idx = state.banned_len;
            state.banned[idx] = ipv4;
            state.banned_len += 1;
        }
    }
}

impl NetworkThreatFilter for RateLimitingThreatFilter {
    fn inspect_packet(&self, remote_ipv4: [u8; 4], payload: &[u8]) -> ThreatVerdict {
        if payload.is_empty() || payload.len() > self.max_packet_bytes {
            return ThreatVerdict::Drop;
        }

        let Ok(mut state) = self.state.lock() else {
            return ThreatVerdict::Drop;
        };

        if state.banned[..state.banned_len].contains(&remote_ipv4) {
            return ThreatVerdict::Drop;
        }

        let ip_key = u32::from_be_bytes(remote_ipv4);
        let slot = (ip_key.wrapping_mul(0x9E37_79B9) as usize) & (BUCKET_SLOTS - 1);
        let now = Instant::now();
        let bucket = &mut state.buckets[slot];

        if !bucket.occupied
            || bucket.ip != ip_key
            || now.duration_since(bucket.window_start) >= self.window
        {
            *bucket = RateBucket {
                ip: ip_key,
                window_start: now,
                count: 1,
                occupied: true,
            };
            return ThreatVerdict::Allow;
        }

        bucket.count = bucket.count.saturating_add(1);
        if bucket.count > self.max_packets_per_window {
            ThreatVerdict::RateLimit
        } else {
            ThreatVerdict::Allow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rate_limiting_threat_filter_verdicts() {
        let filter = RateLimitingThreatFilter::new(2, Duration::from_secs(10), 1024);
        let ip = [192, 168, 1, 10];

        assert_eq!(filter.inspect_packet(ip, &[]), ThreatVerdict::Drop);
        assert_eq!(filter.inspect_packet(ip, &[0u8; 1025]), ThreatVerdict::Drop);

        assert_eq!(filter.inspect_packet(ip, b"pkt1"), ThreatVerdict::Allow);
        assert_eq!(filter.inspect_packet(ip, b"pkt2"), ThreatVerdict::Allow);
        assert_eq!(filter.inspect_packet(ip, b"pkt3"), ThreatVerdict::RateLimit);

        let banned_ip = [10, 0, 0, 5];
        filter.ban_ip(banned_ip);
        assert_eq!(
            filter.inspect_packet(banned_ip, b"pkt1"),
            ThreatVerdict::Drop
        );
    }
}

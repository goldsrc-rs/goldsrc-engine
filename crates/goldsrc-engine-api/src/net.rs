//! Network transport and threat filtering SPI contracts.
//!
//! Note: `ipatlas-core` is intentionally excluded from `goldsrc-engine-api`;
//! concrete threat-intelligence adapters implement [`NetworkThreatFilter`] externally.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Verdict returned by [`NetworkThreatFilter::inspect_packet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum ThreatVerdict {
    /// Packet is clean and allowed to proceed to netchan ingestion.
    #[default]
    Allow = 0,
    /// Source exceeded rate budget; drop without closing session.
    RateLimit = 1,
    /// Malicious or banned source; drop immediately.
    Drop = 2,
}

/// SPI trait for pluggable DDoS / threat-intelligence packet filtering.
pub trait NetworkThreatFilter {
    /// Inspects an incoming datagram from `remote_ipv4` before engine parsing.
    fn inspect_packet(&self, remote_ipv4: [u8; 4], payload: &[u8]) -> ThreatVerdict;
}

/// Transport-layer I/O error for [`ServerTransport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum TransportError {
    /// Non-blocking socket has no datagrams ready.
    WouldBlock,
    /// Invalid or unparseable peer address.
    InvalidAddress,
    /// Provided receive buffer is too small for the datagram.
    BufferTooSmall,
    /// Underlying OS socket failure.
    Io,
}

/// Abstract datagram transport for dedicated/listen servers.
pub trait ServerTransport {
    /// Sends `data` to the peer identified by `addr`.
    fn send_to(&mut self, addr: &str, data: &[u8]) -> Result<usize, TransportError>;

    /// Receives a datagram into `buf`, returning `(byte_len, peer_token)` if available.
    fn recv_from(&mut self, buf: &mut [u8]) -> Result<Option<(usize, u32)>, TransportError>;
}

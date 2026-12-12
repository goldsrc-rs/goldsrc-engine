//! Non-blocking UDP transport wrapper.

use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

use goldsrc_engine_api::{NetworkThreatFilter, ServerTransport, ThreatVerdict, TransportError};

use super::endpoint::NetAddress;
use super::filter::RateLimitingThreatFilter;
use crate::error::NetError;
use crate::protocol::NetChannelHeader;

/// High-throughput non-blocking UDP socket abstraction.
#[derive(Debug)]
pub struct UdpTransport {
    socket: UdpSocket,
    local_addr: NetAddress,
}

impl UdpTransport {
    /// Binds a UDP socket to the requested address in non-blocking mode.
    pub fn bind(addr: NetAddress) -> Result<Self, NetError> {
        let socket = UdpSocket::bind(addr.to_socket_addr())?;
        socket.set_nonblocking(true)?;

        let local_addr = socket.local_addr()?.into();
        Ok(Self { socket, local_addr })
    }

    /// Binds an ephemeral client socket on loopback (`127.0.0.1:0`).
    pub fn bind_ephemeral() -> Result<Self, NetError> {
        Self::bind(NetAddress::loopback(0))
    }

    /// Returns the local bound endpoint.
    #[inline(always)]
    pub const fn local_addr(&self) -> NetAddress {
        self.local_addr
    }

    /// Enables or disables UDP broadcast transmission.
    pub fn set_broadcast(&self, broadcast: bool) -> Result<(), NetError> {
        self.socket.set_broadcast(broadcast)?;
        Ok(())
    }

    /// Receives a datagram into the provided buffer without blocking.
    ///
    /// Returns `Ok(Some((bytes_read, remote_addr)))` on receipt, or `Ok(None)` if no datagram is pending.
    pub fn recv(&self, buf: &mut [u8]) -> Result<Option<(usize, NetAddress)>, NetError> {
        match self.socket.recv_from(buf) {
            Ok((len, remote)) => Ok(Some((len, remote.into()))),
            Err(e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => {
                Ok(None)
            }
            Err(e) => Err(NetError::Io(e)),
        }
    }

    /// Sends a datagram to the specified destination address without blocking.
    pub fn send(&self, buf: &[u8], target: NetAddress) -> Result<usize, NetError> {
        match self.socket.send_to(buf, target.to_socket_addr()) {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(0),
            Err(e) => Err(NetError::Io(e)),
        }
    }
}

/// High-level UDP endpoint wiring [`UdpTransport`], [`NetworkThreatFilter`], and [`ServerTransport`].
#[derive(Debug)]
pub struct UdpEndpoint<F = RateLimitingThreatFilter> {
    transport: UdpTransport,
    threat_filter: F,
    peers: Vec<NetAddress>,
}

impl<F: NetworkThreatFilter> UdpEndpoint<F> {
    /// Binds a [`UdpEndpoint`] to `addr` with the supplied `threat_filter`.
    pub fn bind(addr: NetAddress, threat_filter: F) -> Result<Self, NetError> {
        let transport = UdpTransport::bind(addr)?;
        Ok(Self {
            transport,
            threat_filter,
            peers: Vec::new(),
        })
    }

    /// Binds an ephemeral [`UdpEndpoint`] on `127.0.0.1:0` with the supplied `threat_filter`.
    pub fn bind_ephemeral(threat_filter: F) -> Result<Self, NetError> {
        Self::bind(NetAddress::loopback(0), threat_filter)
    }

    /// Returns the local bound [`NetAddress`].
    #[must_use]
    pub const fn local_addr(&self) -> NetAddress {
        self.transport.local_addr()
    }

    /// Returns a shared reference to the configured threat filter.
    #[must_use]
    pub const fn threat_filter(&self) -> &F {
        &self.threat_filter
    }

    /// Looks up the peer address associated with `peer_token`.
    #[must_use]
    pub fn peer_addr(&self, peer_token: u32) -> Option<NetAddress> {
        self.peers.get(peer_token as usize).copied()
    }

    /// Receives and decodes a NetChannel packet after passing [`NetworkThreatFilter`].
    pub fn recv_netchan(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(NetChannelHeader, usize, u32)>, NetError> {
        loop {
            let Some((len, remote)) = self.transport.recv(buf)? else {
                return Ok(None);
            };
            if self.threat_filter.inspect_packet(remote.ip, &buf[..len]) != ThreatVerdict::Allow {
                continue;
            }
            let (header, _) = NetChannelHeader::decode(&buf[..len])?;
            let token = self.intern_peer(remote);
            return Ok(Some((header, len, token)));
        }
    }

    fn intern_peer(&mut self, addr: NetAddress) -> u32 {
        if let Some(pos) = self.peers.iter().position(|&p| p == addr) {
            return pos as u32;
        }
        let idx = self.peers.len() as u32;
        self.peers.push(addr);
        idx
    }
}

impl<F: NetworkThreatFilter> ServerTransport for UdpEndpoint<F> {
    fn send_to(&mut self, addr: &str, data: &[u8]) -> Result<usize, TransportError> {
        let parsed: SocketAddr = addr.parse().map_err(|_| TransportError::InvalidAddress)?;
        let net_addr = NetAddress::from(parsed);
        self.transport
            .send(data, net_addr)
            .map_err(|_| TransportError::Io)
    }

    fn recv_from(&mut self, buf: &mut [u8]) -> Result<Option<(usize, u32)>, TransportError> {
        loop {
            let maybe_pkt = self.transport.recv(buf).map_err(|_| TransportError::Io)?;
            let Some((len, remote)) = maybe_pkt else {
                return Ok(None);
            };
            if self.threat_filter.inspect_packet(remote.ip, &buf[..len]) == ThreatVerdict::Allow {
                let token = self.intern_peer(remote);
                return Ok(Some((len, token)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn test_udp_endpoint_server_transport_loopback_and_rate_limit() {
        let filter = RateLimitingThreatFilter::new(1, Duration::from_secs(10), 1024);
        let mut server = UdpEndpoint::bind_ephemeral(filter).expect("bind server");
        let mut client =
            UdpEndpoint::bind_ephemeral(RateLimitingThreatFilter::default()).expect("bind client");

        let server_addr = server.local_addr().to_string();
        let sent = client
            .send_to(&server_addr, b"hello-goldsrc")
            .expect("send 1");
        assert_eq!(sent, b"hello-goldsrc".len());

        // Second packet should be dropped by server's rate-limiting threat filter (limit = 1)
        let _ = client.send_to(&server_addr, b"second-pkt").expect("send 2");

        let mut buf = [0u8; 256];
        let mut received = None;
        for _ in 0..20 {
            if let Some(pkt) = server.recv_from(&mut buf).expect("recv_from") {
                received = Some(pkt);
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let (len, token) = received.expect("first packet must be received");
        assert_eq!(&buf[..len], b"hello-goldsrc");
        assert_eq!(server.peer_addr(token), Some(client.local_addr()));

        // Drain: second packet must have been filtered out by RateLimitingThreatFilter
        assert_eq!(server.recv_from(&mut buf).expect("recv_from 2"), None);
    }
}

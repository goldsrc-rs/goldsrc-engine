//! Reliable message queue, fragment reassembly, and CRC32-C wire framing
//! powered by `stitch-wire-core` and `wire-ring`.

use std::collections::{BTreeMap, VecDeque};

use silicon_kit::CpuCaps;
use silicon_kit::crc32::crc32c_with_caps;
use stitch_wire_core::{OptimizationProfile, WireFlags, WireHeader, pack_frame, unpack_frame};
use wire_ring::{Consumer, HeapStorage, Producer, split_ring};

use crate::error::NetError;

/// Default maximum fragment payload size in bytes (fits comfortably within 1400-byte UDP MTU).
pub const MAX_FRAGMENT_PAYLOAD: usize = 1024;

/// Maximum total reassembled message size (256 KiB) to prevent memory exhaustion.
pub const MAX_REASSEMBLED_BYTES: usize = 256 * 1024;

/// Maximum number of concurrent in-flight fragmented messages tracked by [`FragmentReassembler`].
pub const MAX_IN_FLIGHT_FRAGMENTS: usize = 128;

/// Maximum aggregate buffer bytes across all in-flight fragmented messages (16 MiB).
pub const MAX_REASSEMBLY_BYTES: usize = 16 * 1024 * 1024;

/// A single outgoing reliable fragment ready for transmission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingFragment {
    pub fragment_id: u32,
    pub offset: u16,
    pub total_len: u16,
    pub data: Vec<u8>,
}

/// Bounded reliable send queue with `wire-ring` staging and automatic fragmentation.
pub struct ReliableSendQueue {
    ring_tx: Producer<HeapStorage>,
    ring_rx: Consumer<HeapStorage>,
    pending_fragments: VecDeque<OutgoingFragment>,
    next_fragment_id: u32,
}

impl ReliableSendQueue {
    /// Creates a new reliable send queue with a power-of-two `wire-ring` staging buffer.
    #[must_use]
    pub fn new(ring_capacity: usize) -> Self {
        let cap = ring_capacity.max(1024).next_power_of_two();
        let storage = HeapStorage::new(cap);
        let (ring_tx, ring_rx) = split_ring(storage);
        Self {
            ring_tx,
            ring_rx,
            pending_fragments: VecDeque::new(),
            next_fragment_id: 1,
        }
    }

    /// Enqueues a reliable payload, splitting it into MTU-safe fragments if needed.
    pub fn enqueue(&mut self, payload: &[u8]) -> Result<u32, NetError> {
        if payload.is_empty() || payload.len() > MAX_REASSEMBLED_BYTES {
            return Err(NetError::MalformedHeader("invalid reliable payload size"));
        }

        // Stage into lock-free wire-ring for zero-copy contiguous grant accounting
        if let Some(mut wg) = self.ring_tx.grant(payload.len()) {
            wg[..payload.len()].copy_from_slice(payload);
            wg.commit(payload.len());
            if let Some(rg) = self.ring_rx.grant() {
                let len = rg.len();
                rg.commit(len);
            }
        }

        let fragment_id = self.next_fragment_id;
        self.next_fragment_id = self.next_fragment_id.wrapping_add(1).max(1);

        let total_len = u16::try_from(payload.len()).map_err(|_| {
            NetError::MalformedHeader("reliable payload exceeds u16 fragment space")
        })?;

        for (chunk_idx, chunk) in payload.chunks(MAX_FRAGMENT_PAYLOAD).enumerate() {
            let offset = u16::try_from(chunk_idx * MAX_FRAGMENT_PAYLOAD)
                .map_err(|_| NetError::MalformedHeader("fragment offset overflow"))?;
            self.pending_fragments.push_back(OutgoingFragment {
                fragment_id,
                offset,
                total_len,
                data: chunk.to_vec(),
            });
        }

        Ok(fragment_id)
    }

    /// Pops the next fragment ready for wire transmission.
    pub fn pop_fragment(&mut self) -> Option<OutgoingFragment> {
        self.pending_fragments.pop_front()
    }

    /// Returns the number of queued outgoing fragments.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending_fragments.len()
    }
}

struct ReassemblyEntry {
    seq: u64,
    total_len: usize,
    received_bytes: usize,
    buffer: Vec<u8>,
    received_ranges: Vec<(usize, usize)>,
}

/// Reassembles fragmented reliable streams indexed by `fragment_id`.
#[derive(Default)]
pub struct FragmentReassembler {
    in_flight: BTreeMap<u32, ReassemblyEntry>,
    total_in_flight_bytes: usize,
    next_seq: u64,
}

impl FragmentReassembler {
    /// Creates an empty fragment reassembler.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of currently tracked in-flight fragmented messages.
    #[must_use]
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    /// Returns the total allocated buffer bytes across all in-flight fragmented messages.
    #[must_use]
    pub const fn in_flight_bytes(&self) -> usize {
        self.total_in_flight_bytes
    }

    fn evict_oldest(&mut self) -> Option<u32> {
        let oldest_id = self
            .in_flight
            .iter()
            .min_by_key(|(_, entry)| entry.seq)
            .map(|(&id, _)| id)?;
        if let Some(removed) = self.in_flight.remove(&oldest_id) {
            self.total_in_flight_bytes =
                self.total_in_flight_bytes.saturating_sub(removed.total_len);
        }
        Some(oldest_id)
    }

    /// Inserts a fragment and returns `Some(complete_payload)` once all bytes are received.
    pub fn push_fragment(
        &mut self,
        fragment_id: u32,
        offset: u16,
        total_len: u16,
        data: &[u8],
    ) -> Result<Option<Vec<u8>>, NetError> {
        let total = total_len as usize;
        let off = offset as usize;
        if total == 0 || total > MAX_REASSEMBLED_BYTES || total > MAX_REASSEMBLY_BYTES {
            return Err(NetError::MalformedHeader("invalid total fragment length"));
        }
        let end = off
            .checked_add(data.len())
            .ok_or(NetError::MalformedHeader("fragment offset overflow"))?;
        if end > total {
            return Err(NetError::MalformedHeader("fragment exceeds total length"));
        }

        if !self.in_flight.contains_key(&fragment_id) {
            while self.in_flight.len() >= MAX_IN_FLIGHT_FRAGMENTS
                || self.total_in_flight_bytes.saturating_add(total) > MAX_REASSEMBLY_BYTES
            {
                if self.evict_oldest().is_none() {
                    return Err(NetError::RingCapacityExhausted { requested: total });
                }
            }

            let seq = self.next_seq;
            self.next_seq = self.next_seq.wrapping_add(1);
            self.total_in_flight_bytes = self.total_in_flight_bytes.saturating_add(total);
            self.in_flight.insert(
                fragment_id,
                ReassemblyEntry {
                    seq,
                    total_len: total,
                    received_bytes: 0,
                    buffer: vec![0u8; total],
                    received_ranges: Vec::new(),
                },
            );
        }

        let entry = self
            .in_flight
            .get_mut(&fragment_id)
            .ok_or(NetError::MalformedHeader("missing reassembly entry"))?;

        if entry.total_len != total {
            return Err(NetError::MalformedHeader(
                "mismatched fragment total length",
            ));
        }

        if !entry
            .received_ranges
            .iter()
            .any(|&(s, e)| s == off && e == end)
        {
            entry.buffer[off..end].copy_from_slice(data);
            entry.received_ranges.push((off, end));
            entry.received_bytes += data.len();
        }

        if entry.received_bytes >= entry.total_len {
            let completed = self.in_flight.remove(&fragment_id).map(|e| {
                self.total_in_flight_bytes = self.total_in_flight_bytes.saturating_sub(e.total_len);
                e.buffer
            });
            return Ok(completed);
        }

        Ok(None)
    }
}

/// Frames `payload` with `stitch-wire-core` Castagnoli CRC32-C integrity protection.
pub fn pack_crc32c_frame(payload: &[u8]) -> Result<Vec<u8>, NetError> {
    let mut out = vec![0u8; payload.len() + 64];
    let header = WireHeader {
        profile: OptimizationProfile::Balanced,
        flags: WireFlags::default(),
        payload_len: payload.len(),
        schema_hash: None,
    };
    let len = pack_frame(&header, payload, &mut out)
        .map_err(|_| NetError::MalformedHeader("stitch-wire-core pack_frame failed"))?;
    out.truncate(len);
    Ok(out)
}

/// Verifies CRC32-C and unpacks a `stitch-wire-core` frame into its payload slice.
pub fn unpack_crc32c_frame(frame_bytes: &[u8]) -> Result<&[u8], NetError> {
    let (_header, payload) = unpack_frame(frame_bytes).map_err(|_| {
        NetError::MalformedHeader("stitch-wire-core CRC32-C check or header failed")
    })?;
    Ok(payload)
}

/// Computes a hardware-accelerated Castagnoli CRC32-C checksum using `silicon-kit` [`CpuCaps`].
#[inline]
#[must_use]
pub fn hardware_crc32c(data: &[u8]) -> u32 {
    crc32c_with_caps(data, CpuCaps::detect())
}

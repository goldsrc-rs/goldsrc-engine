//! Replay and network telemetry chunk writer powered by `stitch-data-core`.

use stitch_data_core::{FrameFlags, FrameHeader, OptimizationProfile, pack_frame, unpack_frame};

use crate::error::NetError;

/// Writes CRC32-C protected replay/telemetry chunks using `stitch-data-core`.
#[derive(Debug, Default)]
pub struct ReplayTelemetryWriter {
    buffer: Vec<u8>,
    chunk_count: u64,
}

impl ReplayTelemetryWriter {
    /// Creates a new in-memory replay/telemetry chunk writer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a timestamped telemetry/replay payload as a `stitch-data-core` CBP frame.
    pub fn write_chunk(&mut self, tick: u32, payload: &[u8]) -> Result<usize, NetError> {
        let mut framed_payload = Vec::with_capacity(4 + payload.len());
        framed_payload.extend_from_slice(&tick.to_le_bytes());
        framed_payload.extend_from_slice(payload);

        let mut frame_buf = vec![0u8; framed_payload.len() + 64];
        let header = FrameHeader {
            profile: OptimizationProfile::Balanced,
            flags: FrameFlags::default(),
            payload_len: framed_payload.len(),
            schema_hash: None,
        };
        let written = pack_frame(&header, &framed_payload, &mut frame_buf)
            .map_err(|_| NetError::MalformedHeader("stitch-data-core pack_frame failed"))?;

        self.buffer.extend_from_slice(&frame_buf[..written]);
        self.chunk_count += 1;
        Ok(written)
    }

    /// Verifies and decodes a single chunk from `bytes`, returning `(tick, payload, bytes_consumed)`.
    pub fn read_chunk(bytes: &[u8]) -> Result<(u32, &[u8], usize), NetError> {
        let (header, payload) = unpack_frame(bytes)
            .map_err(|_| NetError::MalformedHeader("stitch-data-core unpack_frame failed"))?;
        if payload.len() < 4 {
            return Err(NetError::MalformedHeader(
                "telemetry chunk missing tick header",
            ));
        }
        let tick = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        let header_len = 3
            + stitch_data_core::varint::prefix_varint_len(payload.len() as u64)
            + usize::from(header.schema_hash.is_some()) * 8;
        let consumed = header_len + payload.len() + 4;
        Ok((tick, &payload[4..], consumed))
    }

    /// Returns the accumulated framed byte stream.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buffer
    }

    /// Returns the number of chunks written.
    #[must_use]
    pub const fn chunk_count(&self) -> u64 {
        self.chunk_count
    }
}

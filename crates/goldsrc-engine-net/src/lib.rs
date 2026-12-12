//! Next-Gen Zero-Allocation Rollback Netcode & Protocol 48 Transport for GoldSrc.rs.
//!
//! # Architecture & Guarantees
//! - **Zero Input Lag**: Sub-tick microsecond input capturing via [`UserCmd`].
//! - **Zero Teleportations / Snap-Backs**: Decoupled visual smoothing with exponential decay.
//! - **Zero Desync**: Deterministic rollback simulation and sub-tick lag compensation.
//! - **Mechanical Sympathy**: Mirrored virtual memory DMA ring buffers powered by `wire-ring`.

pub mod buffer;
pub mod connection;
pub mod error;
pub mod lagcomp;
pub mod prediction;
pub mod protocol;
pub mod telemetry;
pub mod transport;

pub use buffer::{AdaptiveJitterBuffer, NetworkRingChannel};
pub use connection::{
    ActiveChannelProfile, CapabilityNegotiator, ClientCapabilities, ConnectionState, FlowStats,
    IncomingPacket, NetConnection, ServerMode,
};
pub use error::NetError;
pub use lagcomp::{
    EntitySnapshot, LagCompHistoryRing, interpolate_subtick_snapshot, ray_intersects_aabb,
};
pub use prediction::{
    MoveVars, PlayerCmd, PlayerState, PredictionEngine, RollbackEngine, RollbackReconciler,
    UserCmd, VisualSmoother,
};
pub use protocol::{
    ClcOpcode, FragmentReassembler, NetChannelHeader, OobMessage, ReliableSendQueue, SvcOpcode,
    pack_crc32c_frame, unpack_crc32c_frame,
};
pub use telemetry::ReplayTelemetryWriter;
pub use transport::{NetAddress, RateLimitingThreatFilter, UdpEndpoint, UdpTransport};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_user_cmd_cache_line_invariants() {
        assert_eq!(std::mem::size_of::<UserCmd>(), 64);
        assert_eq!(std::mem::align_of::<UserCmd>(), 8);
    }

    #[test]
    fn test_visual_smoothing_decay() {
        let mut smoother = VisualSmoother::new();
        smoother.add_prediction_drift([10.0, 0.0, 0.0]);

        assert_eq!(smoother.error_offset()[0], 10.0);

        // Advance 100 ms (~2.5 half-lives)
        smoother.update(0.1);
        assert!(smoother.error_offset()[0] < 1.0);
        assert!(smoother.error_offset()[0] >= 0.0);
    }

    struct FlatWorld;

    impl goldsrc_engine_physics::WorldTrace for FlatWorld {
        fn trace_player_hull(
            &self,
            start: [f32; 3],
            end: [f32; 3],
            _hull_idx: u32,
        ) -> goldsrc_engine_physics::TraceResult {
            if end[2] <= 0.0 {
                let frac = if start[2] > 0.0 {
                    (start[2] / (start[2] - end[2])).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                goldsrc_engine_physics::TraceResult {
                    fraction: frac,
                    endpos: [
                        start[0] + (end[0] - start[0]) * frac,
                        start[1] + (end[1] - start[1]) * frac,
                        0.03125,
                    ],
                    normal: [0.0, 0.0, 1.0],
                    ..Default::default()
                }
            } else {
                goldsrc_engine_physics::TraceResult {
                    fraction: 1.0,
                    endpos: end,
                    normal: [0.0, 0.0, 1.0],
                    ..Default::default()
                }
            }
        }

        fn test_player_position(&self, pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
            if pos[2] < 0.0 { Some(0) } else { None }
        }
    }

    #[test]
    fn test_deterministic_rollback_reconciliation() {
        let mut engine = RollbackReconciler::new(1.0 / 100.0);
        let vars = MoveVars::default();
        let world = FlatWorld;

        let init_state = PlayerState {
            origin: [0.0, 0.0, 1.0],
            on_ground: true,
            ..Default::default()
        };
        engine.reset_state(init_state);

        // 1. Client predicts 10 commands moving forward
        for i in 1..=10 {
            let cmd = UserCmd {
                command_number: i,
                forwardmove: 250.0,
                msec: 10,
                ..Default::default()
            };
            engine.predict_user_cmd(cmd, &vars, &world);
        }

        let predicted_before = *engine.physical_state();
        assert!(predicted_before.origin[0] > 0.0);

        // 2. Server sends authoritative correction for command #5 (e.g. slight discrepancy)
        let mut auth_state = init_state;
        auth_state.origin[0] = 5.0;
        engine.on_server_update(auth_state, 5, &vars, &world);

        // 3. Rollback occurred, replayed up to cmd #10 deterministically
        let predicted_after = *engine.physical_state();
        assert!(predicted_after.origin[0] > 5.0);

        // Visual render origin is smoothly offset, avoiding snapping
        let visual_origin = engine.visual_render_origin();
        assert!(visual_origin[0].is_finite());
    }

    #[test]
    fn test_protocol48_oob_text_roundtrip() {
        let mut buf = [0u8; 256];
        let req = OobMessage::ChallengeRequest;
        let len = req.encode(&mut buf).unwrap();
        assert_eq!(&buf[..len], b"\xff\xff\xff\xffgetchallenge steam\n");
        assert_eq!(OobMessage::decode(&buf[..len]).unwrap(), Some(req));

        let chal = OobMessage::decode(b"\xff\xff\xff\xffA00000000 123456 3\n").unwrap();
        assert_eq!(
            chal,
            Some(OobMessage::ChallengeResponse { challenge: 123_456 })
        );

        let conn = OobMessage::ConnectRequest {
            challenge: 123_456,
            user_info: "\\name\\Player",
        };
        let clen = conn.encode(&mut buf).unwrap();
        assert_eq!(OobMessage::decode(&buf[..clen]).unwrap(), Some(conn));
    }

    #[test]
    fn test_reliable_fragmentation_crc32c_and_telemetry() {
        let mut queue = ReliableSendQueue::new(4096);
        let payload = vec![0xABu8; 2500];
        let frag_id = queue.enqueue(&payload).unwrap();
        assert_eq!(queue.pending_count(), 3);

        let mut reassembler = FragmentReassembler::new();
        let mut reassembled = None;
        while let Some(frag) = queue.pop_fragment() {
            let framed = pack_crc32c_frame(&frag.data).unwrap();
            let unpacked = unpack_crc32c_frame(&framed).unwrap();
            reassembled = reassembler
                .push_fragment(frag_id, frag.offset, frag.total_len, unpacked)
                .unwrap();
        }
        assert_eq!(reassembled, Some(payload));

        let mut writer = ReplayTelemetryWriter::new();
        writer.write_chunk(42, b"tick_ok").unwrap();
        let (tick, data, consumed) = ReplayTelemetryWriter::read_chunk(writer.as_bytes()).unwrap();
        assert_eq!(tick, 42);
        assert_eq!(data, b"tick_ok");
        assert_eq!(consumed, writer.as_bytes().len());
    }

    #[test]
    fn test_server_mode_capability_negotiation() {
        let legacy_client = ClientCapabilities::legacy_protocol_48();
        let nextgen_client = ClientCapabilities::nextgen_goldhub();

        // 1. LegacyStrict Mode
        let negotiator_legacy = CapabilityNegotiator::new(ServerMode::LegacyStrict);
        assert_eq!(
            negotiator_legacy.negotiate(legacy_client).unwrap(),
            ActiveChannelProfile::LegacyProtocol48
        );
        assert_eq!(
            negotiator_legacy.negotiate(nextgen_client).unwrap(),
            ActiveChannelProfile::LegacyProtocol48
        );

        // 2. HybridDualStack Mode
        let negotiator_hybrid = CapabilityNegotiator::new(ServerMode::HybridDualStack);
        assert_eq!(
            negotiator_hybrid.negotiate(legacy_client).unwrap(),
            ActiveChannelProfile::LegacyProtocol48
        );
        assert_eq!(
            negotiator_hybrid.negotiate(nextgen_client).unwrap(),
            ActiveChannelProfile::NextGenFastPath
        );

        // 3. NextGenPure Mode
        let negotiator_nextgen = CapabilityNegotiator::new(ServerMode::NextGenPure);
        assert!(negotiator_nextgen.negotiate(legacy_client).is_err());
        assert_eq!(
            negotiator_nextgen.negotiate(nextgen_client).unwrap(),
            ActiveChannelProfile::NextGenFastPath
        );
    }

    #[test]
    fn test_subtick_lag_compensation_interpolation() {
        let s0 = EntitySnapshot {
            entity_id: 1,
            timestamp_micros: 1_000_000,
            origin: [0.0, 0.0, 0.0],
            angles: [0.0, 0.0, 0.0],
            mins: [-16.0, -16.0, 0.0],
            maxs: [16.0, 16.0, 72.0],
        };

        let s1 = EntitySnapshot {
            entity_id: 1,
            timestamp_micros: 2_000_000,
            origin: [100.0, 0.0, 0.0],
            angles: [0.0, 0.0, 0.0],
            mins: [-16.0, -16.0, 0.0],
            maxs: [16.0, 16.0, 72.0],
        };

        // Midpoint at 1.5s
        let interpolated = interpolate_subtick_snapshot(&s0, &s1, 1_500_000);
        assert!((interpolated.origin[0] - 50.0).abs() < 1e-4);

        // Raycast against historical hitbox
        let ray_origin = [-100.0, 0.0, 36.0];
        let ray_dir = [1.0, 0.0, 0.0];
        let hit = ray_intersects_aabb(
            ray_origin,
            ray_dir,
            interpolated.world_mins(),
            interpolated.world_maxs(),
        );

        assert!(hit.is_some());
        assert!((hit.unwrap() - (150.0 - 16.0)).abs() < 1e-4);
    }
}

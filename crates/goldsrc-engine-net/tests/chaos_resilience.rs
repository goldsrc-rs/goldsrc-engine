//! Chaos engineering resilience tests for `goldsrc-engine-net`.

use goldsrc_engine_net::protocol::reliable::{MAX_IN_FLIGHT_FRAGMENTS, MAX_REASSEMBLY_BYTES};
use goldsrc_engine_net::{
    FragmentReassembler, NetAddress, NetConnection, NetworkRingChannel, ReliableSendQueue,
};

#[test]
fn chaos_fragment_reassembler_flood_enforces_caps() {
    let mut reassembler = FragmentReassembler::new();

    // Flood with > MAX_IN_FLIGHT_FRAGMENTS distinct fragment_ids claiming max u16 total_len.
    for frag_id in 1..=512u32 {
        let res = reassembler.push_fragment(frag_id, 0, u16::MAX, b"ABCD");
        assert!(res.is_ok(), "eviction should prevent OOM or permanent DoS");
        assert!(reassembler.in_flight_count() <= MAX_IN_FLIGHT_FRAGMENTS);
        assert!(reassembler.in_flight_bytes() <= MAX_REASSEMBLY_BYTES);
    }

    // Inject duplicate and malformed/out-of-bounds fragments.
    let dup = reassembler.push_fragment(512, 0, u16::MAX, b"ABCD");
    assert!(dup.is_ok());

    let oob = reassembler.push_fragment(512, u16::MAX, u16::MAX, b"OVERFLOW");
    assert!(oob.is_err(), "out-of-bounds fragment must return Err");

    let zero_len = reassembler.push_fragment(999, 0, 0, b"");
    assert!(zero_len.is_err(), "zero total_len must return Err");

    // Verify a valid fragmented message still reassembles after the flood.
    assert_eq!(
        reassembler.push_fragment(10_000, 0, 8, b"GOLD").unwrap(),
        None
    );
    let completed = reassembler
        .push_fragment(10_000, 4, 8, b"SRC!")
        .unwrap()
        .expect("complete payload");
    assert_eq!(completed, b"GOLDSRC!");
}

#[test]
fn chaos_reliable_50_percent_loss_and_out_of_order_delivery() {
    let payload: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
    let mut send_q = ReliableSendQueue::new(8192);
    let _frag_id = send_q.enqueue(&payload).expect("enqueue payload");

    let mut fragments = Vec::new();
    while let Some(frag) = send_q.pop_fragment() {
        fragments.push(frag);
    }
    assert!(fragments.len() >= 4);

    let mut reassembler = FragmentReassembler::new();
    let mut dropped = Vec::new();

    // First pass: 50% deterministic packet loss + reverse (out-of-order) delivery.
    for (idx, frag) in fragments.iter().enumerate().rev() {
        if idx % 2 == 0 {
            dropped.push(frag.clone());
        } else {
            let out = reassembler
                .push_fragment(frag.fragment_id, frag.offset, frag.total_len, &frag.data)
                .expect("valid fragment");
            assert!(out.is_none());
        }
    }

    // Second pass: retransmit dropped fragments with a duplicate first.
    let mut final_payload = None;
    if let Some(first) = dropped.first() {
        let _ = reassembler
            .push_fragment(
                first.fragment_id,
                first.offset,
                first.total_len,
                &first.data,
            )
            .expect("duplicate fragment");
    }
    for frag in dropped {
        if let Some(done) = reassembler
            .push_fragment(frag.fragment_id, frag.offset, frag.total_len, &frag.data)
            .expect("retransmitted fragment")
        {
            final_payload = Some(done);
        }
    }

    assert_eq!(final_payload.as_deref(), Some(payload.as_slice()));
}

#[test]
fn chaos_channel_wire_ring_saturation_and_recovery() {
    // Receiver uses a 64 KiB ring buffer (Windows VM page granularity) and we burst > 64 KiB.
    let mut rx = NetConnection::new(65536).expect("bind rx");
    let mut tx = NetConnection::new(65536).expect("bind tx");

    let rx_addr: NetAddress = rx.local_addr();
    tx.set_remote(rx_addr);
    tx.rate_limiter_mut().set_rate(100_000_000);
    tx.rate_limiter_mut().replenish(1.0);

    // Burst 100 packets of 1024 bytes each (> 65536 bytes ring capacity).
    let payload = [0x5Au8; 1024];
    for _ in 0..100 {
        tx.send_packet(&payload, false).expect("send burst packet");
    }

    // Pump incoming packets: ring saturates and accounts for dropped packets.
    let mut received = 0usize;
    for i in 0..120u64 {
        if rx.pump_incoming(i * 1000).expect("pump").is_some() {
            received += 1;
        }
    }

    assert!(received > 0, "at least some packets should be dequeued");
    assert!(
        rx.dropped_rx_packets() > 0,
        "ring saturation must increment dropped_rx_packets"
    );
    assert!(
        rx.flow().packets_dropped > 0,
        "ring saturation must be recorded in FlowStats"
    );

    // Verify wire-ring channel itself recovers cleanly after saturation drains.
    let mut ring = NetworkRingChannel::new(65536).expect("create ring");
    let mut enqueued = 0usize;
    while ring.enqueue_packet(rx_addr, &payload).is_ok() {
        enqueued += 1;
    }
    assert!(enqueued > 0);
    assert!(
        ring.enqueue_packet(rx_addr, &payload).is_err(),
        "saturated ring must return Err"
    );

    let mut scratch = [0u8; 2048];
    let mut dequeued = 0usize;
    while ring
        .dequeue_packet(&mut scratch)
        .expect("dequeue")
        .is_some()
    {
        dequeued += 1;
    }
    assert_eq!(dequeued, enqueued);

    ring.enqueue_packet(rx_addr, b"RECOVER")
        .expect("ring must accept packets after draining");
    let (len, _) = ring
        .dequeue_packet(&mut scratch)
        .expect("dequeue recovery")
        .expect("recovery packet present");
    assert_eq!(&scratch[..len], b"RECOVER");
}

//! Empirical ecosystem-grade scoreboard harness for `GoldSrc.rs`.
//!
//! Run with:
//! `cargo bench -p goldsrc-engine --bench engine_scoreboard`

use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

use goldsrc_engine::GoldSrcEngine;
use goldsrc_engine::ffi::GhostEdictTable;
use goldsrc_engine::formats::codecs::AssetDecoder;
use goldsrc_engine::formats::codecs::legacy::Bsp30Decoder;
use goldsrc_engine::formats::pipeline::AssetPipeline;
use goldsrc_engine::formats::transpile::compile_bsp_collision;
use goldsrc_engine::ir::{
    ClipNode, CollisionHull, CollisionModel, CollisionPlane, KinematicsIr, MoveVars, PlayerCmd,
    PlayerState,
};
use goldsrc_engine::net::protocol::reliable::hardware_crc32c;
use goldsrc_engine::physics::{BspWorldCollision, pm_player_move};
use goldsrc_engine_ffi::{EdictHandle, GhostEdict};

fn make_synthetic_bsp30() -> Vec<u8> {
    // Minimal valid BSP30 (version 30, 15 empty lumps).
    // Header is 4 + 15 * 8 = 124 bytes.
    let mut out = vec![0u8; 124];
    out[0..4].copy_from_slice(&30u32.to_le_bytes());
    for i in 0..15 {
        let base = 4 + i * 8;
        out[base..base + 4].copy_from_slice(&124u32.to_le_bytes());
        out[base + 4..base + 8].copy_from_slice(&0u32.to_le_bytes());
    }
    out
}

fn make_synthetic_mdl() -> Vec<u8> {
    let mut mdl = vec![0u8; 244];
    mdl[0..4].copy_from_slice(b"IDST");
    mdl[4..8].copy_from_slice(&10i32.to_le_bytes());
    mdl[72..76].copy_from_slice(&244i32.to_le_bytes());
    mdl
}

fn make_synthetic_wav(sample_rate: u32, channels: u16, sample_count: usize) -> Vec<u8> {
    let data_bytes_len = (sample_count * 2) as u32;
    let riff_size = 36 + data_bytes_len;
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;

    let mut out = Vec::with_capacity(44 + data_bytes_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_len.to_le_bytes());
    for i in 0..sample_count {
        let sample = i16::try_from((i * 97) % 16384).unwrap_or(0) - 8192;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn make_synthetic_collision_model() -> CollisionModel {
    let planes = vec![CollisionPlane {
        normal: [0.0, 0.0, 1.0],
        distance: 0.0,
        plane_type: 2,
    }];
    let clip_nodes = vec![ClipNode {
        plane_index: 0,
        children: [-1, -2],
    }];
    let hulls = vec![
        CollisionHull {
            hull_index: 0,
            root_node: 0,
            clip_nodes: clip_nodes.clone(),
        },
        CollisionHull {
            hull_index: 1,
            root_node: 0,
            clip_nodes,
        },
    ];
    CollisionModel {
        hulls,
        planes,
        brush_entities: Vec::new(),
        visdata: Vec::new(),
    }
}

fn try_load_dust2_from_env() -> Option<(Vec<u8>, CollisionModel, PathBuf)> {
    let base = PathBuf::from(std::env::var_os("GOLDS_GAME_DIR")?);
    let candidates = [
        base.join("cstrike/maps/de_dust2.bsp"),
        base.join("maps/de_dust2.bsp"),
        base.join("de_dust2.bsp"),
    ];
    let bsp_path = candidates.into_iter().find(|p| p.is_file())?;
    let bytes = std::fs::read(&bsp_path).ok()?;
    let bsp = Bsp30Decoder.decode(&bytes).ok()?;
    let model = compile_bsp_collision(&bsp).ok()?;
    Some((bytes, model, bsp_path))
}

fn bench_step_frame() {
    let mut engine = GoldSrcEngine::new();
    for _ in 0..10_000 {
        let _ = black_box(engine.step_frame(black_box(0.01)));
    }
    let iters: u64 = 1_000_000;
    let start = Instant::now();
    for _ in 0..iters {
        let res = engine.step_frame(black_box(0.01));
        let _ = black_box(res);
    }
    let elapsed = start.elapsed();
    let ns_op = elapsed.as_secs_f64() * 1e9 / iters as f64;
    let ops_sec = iters as f64 / elapsed.as_secs_f64();
    println!(
        "[1] SMA 5-phase GoldSrcEngine::step_frame() : {ns_op:8.2} ns/op | {ops_sec:12.0} ticks/sec ({iters} iters)"
    );
}

fn bench_physics(collision_model: &CollisionModel, bsp_label: &str) {
    let world = BspWorldCollision::new(collision_model);
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        forward_move: 250.0,
        ..Default::default()
    };
    let mut player = PlayerState {
        origin: [0.0, 0.0, 64.0],
        on_ground: true,
        ..Default::default()
    };

    for _ in 0..5_000 {
        pm_player_move(
            black_box(&mut player),
            black_box(&cmd),
            black_box(&vars),
            black_box(0.01),
            &world,
        );
    }

    let iters: u64 = 250_000;
    let start = Instant::now();
    for i in 0..iters {
        if i.trailing_zeros() >= 10 {
            player.origin = [0.0, 0.0, 64.0];
            player.velocity = [0.0, 0.0, 0.0];
        }
        pm_player_move(
            black_box(&mut player),
            black_box(&cmd),
            black_box(&vars),
            black_box(0.01),
            &world,
        );
    }
    let elapsed = start.elapsed();
    let ns_op = elapsed.as_secs_f64() * 1e9 / iters as f64;
    let ticks_sec = iters as f64 / elapsed.as_secs_f64();
    println!(
        "[2] pm_player_move::<BspWorldCollision>    : {ns_op:8.2} ns/op | {ticks_sec:12.0} ticks/sec [{bsp_label}]"
    );
}

fn bench_assets(bsp_bytes_for_cache: &[u8]) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pipeline = AssetPipeline::new(tmp.path());

    let t_cold = Instant::now();
    let _ = black_box(
        pipeline
            .load_bsp_level_full_with_search_dirs(bsp_bytes_for_cache, &[])
            .expect("cold bsp"),
    );
    let cold_bsp_us = t_cold.elapsed().as_secs_f64() * 1e6;

    let bsp_hits = 100u64;
    let t_warm = Instant::now();
    for _ in 0..bsp_hits {
        let _ = black_box(
            pipeline
                .load_bsp_level_full_with_search_dirs(bsp_bytes_for_cache, &[])
                .expect("warm bsp"),
        );
    }
    let warm_bsp_us = t_warm.elapsed().as_secs_f64() * 1e6 / bsp_hits as f64;
    let bsp_speedup = cold_bsp_us / warm_bsp_us.max(1e-9);
    println!(
        "[3a] AssetPipeline BSP ({} B)       : cold {cold_bsp_us:8.2} us | warm {warm_bsp_us:8.2} us | {bsp_speedup:6.2}x speedup",
        bsp_bytes_for_cache.len()
    );

    let mdl_bytes = make_synthetic_mdl();
    let t_cold = Instant::now();
    let _ = black_box(pipeline.load_mdl_cached(&mdl_bytes).expect("cold mdl"));
    let cold_mdl_us = t_cold.elapsed().as_secs_f64() * 1e6;

    let asset_hits = 1_000u64;
    let t_warm = Instant::now();
    for _ in 0..asset_hits {
        let _ = black_box(pipeline.load_mdl_cached(&mdl_bytes).expect("warm mdl"));
    }
    let warm_mdl_us = t_warm.elapsed().as_secs_f64() * 1e6 / asset_hits as f64;
    let mdl_speedup = cold_mdl_us / warm_mdl_us.max(1e-9);
    println!(
        "[3b] AssetPipeline MDL ({} B)         : cold {cold_mdl_us:8.2} us | warm {warm_mdl_us:8.2} us | {mdl_speedup:6.2}x speedup",
        mdl_bytes.len()
    );

    let wav_bytes = make_synthetic_wav(22050, 1, 4096);
    let t_cold = Instant::now();
    let _ = black_box(pipeline.load_wav_cached(&wav_bytes).expect("cold wav"));
    let cold_wav_us = t_cold.elapsed().as_secs_f64() * 1e6;

    let t_warm = Instant::now();
    for _ in 0..asset_hits {
        let _ = black_box(pipeline.load_wav_cached(&wav_bytes).expect("warm wav"));
    }
    let warm_wav_us = t_warm.elapsed().as_secs_f64() * 1e6 / asset_hits as f64;
    let wav_speedup = cold_wav_us / warm_wav_us.max(1e-9);
    println!(
        "[3c] AssetPipeline WAV ({} B)        : cold {cold_wav_us:8.2} us | warm {warm_wav_us:8.2} us | {wav_speedup:6.2}x speedup",
        wav_bytes.len()
    );
}

fn bench_edicts() {
    let mut table = GhostEdictTable::new();
    let scan_iters: u64 = 100_000;
    let kin = KinematicsIr {
        origin: [128.0, -64.0, 32.0],
        velocity: [250.0, 0.0, 0.0],
        angles: [0.0, 90.0, 0.0],
        ..Default::default()
    };

    let start = Instant::now();
    let mut checksum = 0.0f32;
    for _ in 0..scan_iters {
        for idx in (0..2048u16).step_by(32) {
            table
                .write_kinematics(EdictHandle(idx), kin, 0x00FF)
                .expect("valid edict");
        }
        let drained = table.drain_dirty(|_h, edict| {
            checksum += edict.kinematics.origin[0];
        });
        let _ = black_box(drained);
    }
    let _ = black_box(checksum);
    let elapsed = start.elapsed();
    let ns_scan = elapsed.as_secs_f64() * 1e9 / scan_iters as f64;
    let scans_sec = scan_iters as f64 / elapsed.as_secs_f64();
    println!(
        "[4] GhostEdictTable 64/2048 dirty scan     : {ns_scan:8.2} ns/scan | {scans_sec:11.0} scans/sec (size={}B, align={}B)",
        core::mem::size_of::<GhostEdict>(),
        core::mem::align_of::<GhostEdict>(),
    );
}

fn bench_crc32c() {
    for &(label, size) in &[("1400B MTU packet", 1400usize), ("64KB chunk", 65536usize)] {
        let payload: Vec<u8> = (0..size).map(|i| (i & 0xFF) as u8).collect();
        for _ in 0..1_000 {
            let _ = black_box(hardware_crc32c(black_box(&payload)));
        }
        let iters: u64 = if size <= 2048 { 1_000_000 } else { 100_000 };
        let start = Instant::now();
        let mut acc = 0u32;
        for _ in 0..iters {
            acc ^= hardware_crc32c(black_box(&payload));
        }
        let _ = black_box(acc);
        let elapsed = start.elapsed();
        let ns_op = elapsed.as_secs_f64() * 1e9 / iters as f64;
        let total_bytes = (size as f64) * (iters as f64);
        let mb_sec = total_bytes / (1024.0 * 1024.0) / elapsed.as_secs_f64();
        println!("[5] hardware_crc32c ({label:<16})     : {ns_op:8.2} ns/op | {mb_sec:9.2} MB/s");
    }
}

fn main() {
    println!("==================================================================");
    println!("GoldSrc.rs Empirical Engine Scoreboard");
    println!("==================================================================");

    bench_step_frame();

    let real_bsp = try_load_dust2_from_env();
    let (bsp_bytes_for_cache, bsp_label, collision_model) = match &real_bsp {
        Some((bytes, model, path)) => (
            bytes.clone(),
            format!("real BSP ({})", path.display()),
            model.clone(),
        ),
        None => (
            make_synthetic_bsp30(),
            "synthetic BSP30 + floor CollisionModel".to_string(),
            make_synthetic_collision_model(),
        ),
    };

    bench_physics(&collision_model, &bsp_label);
    bench_assets(&bsp_bytes_for_cache);
    bench_edicts();
    bench_crc32c();
    println!("==================================================================");
}

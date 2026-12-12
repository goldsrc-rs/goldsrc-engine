//! Criterion microbenchmarks for `GoldSrc.rs` hot paths.
//!
//! Run with:
//! `cargo bench -p goldsrc-engine --bench criterion_hotpath`

use std::hint::black_box;
use std::path::PathBuf;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use goldsrc_engine::GoldSrcEngine;
use goldsrc_engine::ffi::{EdictHandle, GhostEdictTable};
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

fn make_synthetic_bsp30() -> Vec<u8> {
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

fn load_bsp_and_collision() -> (Vec<u8>, CollisionModel) {
    if let Some(base_os) = std::env::var_os("GOLDS_GAME_DIR") {
        let base = PathBuf::from(base_os);
        for candidate in [
            base.join("cstrike/maps/de_dust2.bsp"),
            base.join("maps/de_dust2.bsp"),
            base.join("de_dust2.bsp"),
        ] {
            if candidate.is_file()
                && let Ok(bytes) = std::fs::read(&candidate)
                && let Ok(bsp) = Bsp30Decoder.decode(&bytes)
                && let Ok(model) = compile_bsp_collision(&bsp)
            {
                return (bytes, model);
            }
        }
    }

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
    let model = CollisionModel {
        hulls,
        planes,
        brush_entities: Vec::new(),
        visdata: Vec::new(),
    };
    (make_synthetic_bsp30(), model)
}

fn bench_engine_step(c: &mut Criterion) {
    let mut engine = GoldSrcEngine::new();
    c.bench_function("engine/sma_5phase_step_frame", |b| {
        b.iter(|| black_box(engine.step_frame(black_box(0.01)).expect("step_frame")));
    });
}

fn bench_physics_move(c: &mut Criterion) {
    let (_bsp_bytes, model) = load_bsp_and_collision();
    let world = BspWorldCollision::new(&model);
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

    c.bench_function("physics/pm_player_move_bsp_world", |b| {
        b.iter(|| {
            player.origin = [0.0, 0.0, 64.0];
            player.velocity = [0.0, 0.0, 0.0];
            pm_player_move(
                black_box(&mut player),
                black_box(&cmd),
                black_box(&vars),
                black_box(0.01),
                &world,
            );
        });
    });
}

fn bench_asset_cache(c: &mut Criterion) {
    let (bsp_bytes, _model) = load_bsp_and_collision();
    let mdl_bytes = make_synthetic_mdl();
    let wav_bytes = make_synthetic_wav(22050, 1, 4096);

    let tmp = tempfile::tempdir().expect("tempdir");
    let pipeline = AssetPipeline::new(tmp.path());
    let _ = pipeline
        .load_bsp_level_full_with_search_dirs(&bsp_bytes, &[])
        .expect("prime bsp cache");
    let _ = pipeline
        .load_mdl_cached(&mdl_bytes)
        .expect("prime mdl cache");
    let _ = pipeline
        .load_wav_cached(&wav_bytes)
        .expect("prime wav cache");

    let mut group = c.benchmark_group("assets");
    group.bench_function("warm_bsp_mmap_hit", |b| {
        b.iter(|| {
            black_box(
                pipeline
                    .load_bsp_level_full_with_search_dirs(black_box(&bsp_bytes), &[])
                    .expect("bsp cache hit"),
            )
        });
    });
    group.bench_function("warm_mdl_mmap_hit", |b| {
        b.iter(|| {
            black_box(
                pipeline
                    .load_mdl_cached(black_box(&mdl_bytes))
                    .expect("mdl cache hit"),
            )
        });
    });
    group.bench_function("warm_wav_mmap_hit", |b| {
        b.iter(|| {
            black_box(
                pipeline
                    .load_wav_cached(black_box(&wav_bytes))
                    .expect("wav cache hit"),
            )
        });
    });
    group.finish();
}

fn bench_edict_table(c: &mut Criterion) {
    let mut table = GhostEdictTable::new();
    let kin = KinematicsIr {
        origin: [128.0, -64.0, 32.0],
        velocity: [250.0, 0.0, 0.0],
        angles: [0.0, 90.0, 0.0],
        ..Default::default()
    };

    c.bench_function("ffi/ghost_edict_table_64_dirty_scan", |b| {
        b.iter(|| {
            for idx in (0..2048u16).step_by(32) {
                table
                    .write_kinematics(EdictHandle(idx), kin, 0x00FF)
                    .expect("valid edict");
            }
            let mut sum = 0.0f32;
            let count = table.drain_dirty(|_h, edict| {
                sum += edict.kinematics.origin[0];
            });
            black_box((count, sum))
        });
    });
}

fn bench_crc32c(c: &mut Criterion) {
    let mut group = c.benchmark_group("net/hardware_crc32c");
    for &size in &[1400usize, 65536usize] {
        let payload: Vec<u8> = (0..size).map(|i| (i & 0xFF) as u8).collect();
        group.throughput(Throughput::Bytes(size as u64));
        group.bench_function(format!("{size}B"), |b| {
            b.iter(|| black_box(hardware_crc32c(black_box(&payload))));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_engine_step,
    bench_physics_move,
    bench_asset_cache,
    bench_edict_table,
    bench_crc32c
);
criterion_main!(benches);

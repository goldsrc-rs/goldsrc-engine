//! Zero-allocation proof test for hot `GoldSrcEngine::step_frame` SMA ticks and `pm_player_move`.

use goldsrc_engine::GoldSrcEngine;
use goldsrc_engine::api::spatial::WorldTrace;
use goldsrc_engine::ir::{CONTENTS_EMPTY, MoveVars, PlayerCmd, PlayerState, TraceResult};
use goldsrc_engine::physics::pm_player_move;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

struct FlatGroundWorld;

impl WorldTrace for FlatGroundWorld {
    fn trace_player_hull(&self, _start: [f32; 3], end: [f32; 3], _hull_idx: u32) -> TraceResult {
        if end[2] <= 0.0 {
            TraceResult {
                endpos: [end[0], end[1], 0.0],
                normal: [0.0, 0.0, 1.0],
                fraction: 0.5,
                ..Default::default()
            }
        } else {
            TraceResult {
                endpos: end,
                fraction: 1.0,
                ..Default::default()
            }
        }
    }

    fn test_player_position(&self, pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
        if pos[2] < 0.0 { Some(0) } else { None }
    }

    fn point_contents(&self, _point: [f32; 3]) -> i32 {
        CONTENTS_EMPTY
    }
}

#[test]
fn test_zero_heap_allocations_in_hot_step_frame_and_pm_player_move() {
    let mut engine = GoldSrcEngine::new();
    let world = FlatGroundWorld;
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        forward_move: 250.0,
        ..Default::default()
    };
    let mut player = PlayerState {
        origin: [0.0, 0.0, 36.0],
        on_ground: true,
        ..Default::default()
    };

    // Warm up one tick outside profiler
    engine.step_frame(0.01).expect("warmup step_frame");
    pm_player_move(&mut player, &cmd, &vars, 0.01, &world);

    let _profiler = dhat::Profiler::builder().testing().build();

    for _ in 0..100 {
        let outcome = engine.step_frame(0.01).expect("hot step_frame");
        assert_eq!(outcome.completed_phases_mask, 0b1_1111);
        pm_player_move(&mut player, &cmd, &vars, 0.01, &world);
    }

    let stats = dhat::HeapStats::get();
    assert_eq!(
        stats.total_blocks, 0,
        "hot loop must perform 0 heap allocations (total_blocks = {})",
        stats.total_blocks
    );
    assert_eq!(
        stats.total_bytes, 0,
        "hot loop must allocate 0 heap bytes (total_bytes = {})",
        stats.total_bytes
    );
    assert_eq!(stats.curr_blocks, 0);
    assert_eq!(stats.curr_bytes, 0);
}

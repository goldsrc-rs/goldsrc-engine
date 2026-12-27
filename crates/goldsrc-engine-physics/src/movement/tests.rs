//! Unit tests for movement submodule primitives.

use super::*;
use goldsrc_formats_ir::{MoveVars, PlayerCmd, PlayerState};

#[test]
fn test_angle_vectors_cardinal() {
    let (fwd, right, up) = angle_vectors([0.0, 0.0, 0.0]);
    assert!((fwd[0] - 1.0).abs() < 1e-5);
    assert!(fwd[1].abs() < 1e-5);
    assert!(fwd[2].abs() < 1e-5);

    assert!(right[0].abs() < 1e-5);
    assert!((right[1] + 1.0).abs() < 1e-5);
    assert!(right[2].abs() < 1e-5);

    assert!(up[0].abs() < 1e-5);
    assert!(up[1].abs() < 1e-5);
    assert!((up[2] - 1.0).abs() < 1e-5);
}

#[test]
fn test_pm_check_velocity_clamps_and_sanitizes() {
    let mut vel = [f32::NAN, 5000.0, -5000.0];
    let mut origin = [f32::INFINITY, 10.0, -10.0];
    pm_check_velocity(&mut vel, &mut origin, 2000.0);
    assert_eq!(vel, [0.0, 2000.0, -2000.0]);
    assert_eq!(origin, [0.0, 10.0, -10.0]);
}

#[test]
fn test_pm_clip_velocity_wall_and_floor() {
    let (out, blocked) = pm_clip_velocity([100.0, 50.0, -100.0], [0.0, 0.0, 1.0], 1.0);
    assert_eq!(blocked & 0x01, 0x01);
    assert!((out[0] - 100.0).abs() < 1e-5);
    assert!((out[1] - 50.0).abs() < 1e-5);
    assert!(out[2].abs() < 1e-5);
}

#[test]
fn test_pm_spline_fraction_endpoints() {
    assert!((pm_spline_fraction(0.0, 2.5) - 0.0).abs() < 1e-6);
    assert!((pm_spline_fraction(0.4, 2.5) - 1.0).abs() < 1e-6);
    assert!((pm_spline_fraction(0.2, 2.5) - 0.5).abs() < 1e-6);
}

#[test]
fn test_pm_noclip_move_clamps_maxspeed() {
    let mut state = PlayerState::default();
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        forward_move: 1000.0,
        ..PlayerCmd::default()
    };
    pm_noclip_move(
        &mut state,
        &cmd,
        &vars,
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        0.5,
    );
    assert!((state.velocity[0] - vars.maxspeed).abs() < 1e-4);
    assert!((state.origin[0] - vars.maxspeed * 0.5).abs() < 1e-4);
}

#[test]
fn test_walk_on_solid_floor_reaches_full_speed_without_false_edgefriction() {
    struct SolidFloorWorld;

    impl goldsrc_engine_api::spatial::WorldTrace for SolidFloorWorld {
        fn trace_player_hull(
            &self,
            start: [f32; 3],
            end: [f32; 3],
            hull_idx: u32,
        ) -> goldsrc_formats_ir::TraceResult {
            // Solid floor slab at Z <= 0: point hull detects floor surface cleanly,
            // while a probe starting already below Z=0 returns all_solid=true, fraction=0.0.
            let floor_z = if hull_idx == goldsrc_formats_ir::HULL_POINT {
                0.0
            } else {
                36.0
            };
            if start[2] < floor_z && end[2] < floor_z {
                return goldsrc_formats_ir::TraceResult {
                    start_solid: true,
                    all_solid: true,
                    fraction: 0.0,
                    endpos: start,
                    normal: [0.0, 0.0, 1.0],
                    hit_entity: 0,
                };
            }
            if end[2] <= floor_z {
                let frac = if start[2] > floor_z {
                    ((start[2] - floor_z) / (start[2] - end[2])).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return goldsrc_formats_ir::TraceResult {
                    start_solid: start[2] < floor_z,
                    all_solid: false,
                    fraction: frac,
                    endpos: [
                        start[0] + (end[0] - start[0]) * frac,
                        start[1] + (end[1] - start[1]) * frac,
                        floor_z + 0.03125,
                    ],
                    normal: [0.0, 0.0, 1.0],
                    hit_entity: 0,
                };
            }
            goldsrc_formats_ir::TraceResult {
                start_solid: false,
                all_solid: false,
                fraction: 1.0,
                endpos: end,
                normal: [0.0, 0.0, 1.0],
                hit_entity: 0,
            }
        }

        fn test_player_position(&self, pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
            if pos[2] < 36.0 { Some(0) } else { None }
        }
    }

    let world = SolidFloorWorld;
    let vars = MoveVars::default();
    let mut state = PlayerState {
        origin: [0.0, 0.0, 36.03125],
        on_ground: true,
        ..PlayerState::default()
    };
    let cmd = PlayerCmd {
        forward_move: vars.maxspeed,
        ..PlayerCmd::default()
    };

    for _ in 0..256 {
        pm_player_move(&mut state, &cmd, &vars, 1.0 / 128.0, &world);
    }

    assert!(
        state.velocity[0] > 245.0,
        "Walking on solid floor must reach > 245 u/s without false edgefriction, got {}",
        state.velocity[0]
    );
}

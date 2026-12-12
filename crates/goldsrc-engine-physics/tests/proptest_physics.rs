//! Property-based fuzzing tests for `goldsrc-engine-physics` NaN/Inf/extreme input resilience.

use goldsrc_engine_physics::{
    MoveVars, PlayerCmd, PlayerState, TraceResult, WorldTrace, pm_accelerate, pm_check_velocity,
    pm_friction, pm_player_move,
};
use proptest::prelude::*;

struct FlatWorld;

impl WorldTrace for FlatWorld {
    fn trace_player_hull(&self, start: [f32; 3], end: [f32; 3], _hull_idx: u32) -> TraceResult {
        if end[2] <= 0.0 {
            let frac = if start[2] > 0.0 && (start[2] - end[2]).is_finite() {
                (start[2] / (start[2] - end[2])).clamp(0.0, 1.0)
            } else {
                0.0
            };
            TraceResult {
                start_solid: start[2] < 0.0,
                all_solid: false,
                fraction: frac,
                endpos: [
                    start[0] + (end[0] - start[0]) * frac,
                    start[1] + (end[1] - start[1]) * frac,
                    0.03125,
                ],
                normal: [0.0, 0.0, 1.0],
                hit_entity: 0,
            }
        } else {
            TraceResult {
                start_solid: false,
                all_solid: false,
                fraction: 1.0,
                endpos: end,
                normal: [0.0, 0.0, 1.0],
                hit_entity: 0,
            }
        }
    }

    fn test_player_position(&self, pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
        if pos[2] < 0.0 { Some(0) } else { None }
    }
}

fn extreme_f32() -> impl Strategy<Value = f32> {
    prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(f32::NAN),
        Just(f32::INFINITY),
        Just(f32::NEG_INFINITY),
        Just(f32::MAX),
        Just(f32::MIN),
        Just(1.0e30),
        Just(-1.0e30),
        any::<f32>(),
    ]
}

fn extreme_vec3() -> impl Strategy<Value = [f32; 3]> {
    [extreme_f32(), extreme_f32(), extreme_f32()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn fuzz_pm_check_velocity_always_produces_finite_outputs(
        mut vel in extreme_vec3(),
        mut origin in extreme_vec3(),
        maxvel in extreme_f32(),
    ) {
        pm_check_velocity(&mut vel, &mut origin, maxvel);
        prop_assert!(vel.iter().all(|v| v.is_finite()));
        prop_assert!(origin.iter().all(|o| o.is_finite()));
    }

    #[test]
    fn fuzz_pm_friction_and_accelerate_stay_finite(
        vel in extreme_vec3(),
        wishdir in extreme_vec3(),
        wishspeed in extreme_f32(),
        accel in extreme_f32(),
        dt in extreme_f32(),
    ) {
        let mut state = PlayerState {
            velocity: vel,
            on_ground: true,
            ..Default::default()
        };
        let vars = MoveVars::default();
        pm_friction(&mut state, &vars, dt);
        prop_assert!(state.velocity.iter().all(|v| v.is_finite()));

        let mut acc_vel = state.velocity;
        pm_accelerate(&mut acc_vel, wishdir, wishspeed, accel, 1.0, dt);
        prop_assert!(acc_vel.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn fuzz_pm_player_move_handles_extreme_state_and_inputs(
        vel in extreme_vec3(),
        origin in extreme_vec3(),
        view_angles in extreme_vec3(),
        forwardmove in extreme_f32(),
        sidemove in extreme_f32(),
    ) {
        let mut state = PlayerState {
            origin,
            velocity: vel,
            on_ground: true,
            ..Default::default()
        };
        let cmd = PlayerCmd {
            view_angles,
            forward_move: forwardmove,
            side_move: sidemove,
            ..Default::default()
        };
        let vars = MoveVars::default();
        let world = FlatWorld;

        pm_player_move(&mut state, &cmd, &vars, 1.0 / 128.0, &world);
        prop_assert!(state.origin.iter().all(|o| o.is_finite()));
        prop_assert!(state.velocity.iter().all(|v| v.is_finite()));
    }
}

//! Golden vector tests validating ReGameDLL `pm_shared.cpp` parity.

use goldsrc_engine_api::physics::MovementKernel;
use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_engine_physics::{
    GoldSrcMovementKernel, MovementFsm, MovementRegime, MovementStepInput, pm_accelerate,
    pm_air_accelerate, pm_check_velocity, pm_check_water, pm_friction, pm_friction_with_world,
    pm_jump, pm_player_move,
};
use goldsrc_formats_ir::{
    CONTENTS_EMPTY, CONTENTS_WATER, IN_FORWARD, IN_JUMP, JUMP_IMPULSE, MoveType, MoveVars,
    PlayerCmd, PlayerState, TraceResult,
};
use machine_core::{Machine, Step};

struct FlatFloorWorld {
    floor_z: f32,
    water_z: Option<f32>,
    drop_off_x: Option<f32>,
}

impl WorldTrace for FlatFloorWorld {
    fn trace_player_hull(&self, start: [f32; 3], end: [f32; 3], _hull_idx: u32) -> TraceResult {
        if let Some(edge_x) = self.drop_off_x
            && start[0] > edge_x
        {
            return TraceResult {
                fraction: 1.0,
                endpos: end,
                ..Default::default()
            };
        }
        if end[2] <= self.floor_z {
            let frac = if start[2] > self.floor_z {
                ((start[2] - self.floor_z) / (start[2] - end[2])).clamp(0.0, 1.0)
            } else {
                0.0
            };
            TraceResult {
                fraction: frac,
                endpos: [
                    start[0] + (end[0] - start[0]) * frac,
                    start[1] + (end[1] - start[1]) * frac,
                    self.floor_z + 0.03125,
                ],
                normal: [0.0, 0.0, 1.0],
                start_solid: start[2] < self.floor_z,
                all_solid: false,
                hit_entity: 0,
            }
        } else {
            TraceResult {
                fraction: 1.0,
                endpos: end,
                ..Default::default()
            }
        }
    }

    fn test_player_position(&self, pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
        if pos[2] < self.floor_z { Some(0) } else { None }
    }

    fn point_contents(&self, point: [f32; 3]) -> i32 {
        if let Some(wz) = self.water_z
            && point[2] <= wz
        {
            return CONTENTS_WATER;
        }
        CONTENTS_EMPTY
    }
}

#[test]
fn golden_pm_accelerate_uses_wishspeed_and_surface_friction() {
    let mut vel = [0.0, 0.0, 0.0];
    let dt = 0.01;
    // ReGameDLL: accelspeed = accel * dt * wishspeed * surface_friction = 5.0 * 0.01 * 250.0 * 0.5 = 6.25
    pm_accelerate(&mut vel, [1.0, 0.0, 0.0], 250.0, 5.0, 0.5, dt);
    assert!((vel[0] - 6.25).abs() < 1e-5);
}

#[test]
fn golden_pm_air_accelerate_caps_wishspeed_at_30() {
    let mut vel = [250.0, 0.0, 0.0];
    let dt = 0.01;
    // ReGameDLL PM_AirAccelerate: wishspd = min(250, 30) = 30 for addspeed,
    // accelspeed = airaccel * wishspeed * dt = 10 * 250 * 0.01 = 25.0 (clamped to addspeed 30.0)
    pm_air_accelerate(&mut vel, [0.0, 1.0, 0.0], 250.0, 10.0, dt);
    assert!((vel[0] - 250.0).abs() < 1e-5);
    assert!((vel[1] - 25.0).abs() < 1e-5);
}

#[test]
fn golden_pm_friction_zeros_below_0_1_and_applies_edgefriction() {
    let vars = MoveVars::default();
    let mut slow = PlayerState {
        velocity: [0.05, 0.05, 0.0],
        on_ground: true,
        ..Default::default()
    };
    pm_friction(&mut slow, &vars, 0.01);
    assert_eq!(slow.velocity, [0.0, 0.0, 0.0]);

    let world_edge = FlatFloorWorld {
        floor_z: 0.0,
        water_z: None,
        drop_off_x: Some(10.0),
    };
    let mut at_edge = PlayerState {
        origin: [20.0, 0.0, 36.0],
        velocity: [200.0, 0.0, 0.0],
        on_ground: true,
        ..Default::default()
    };
    pm_friction_with_world(&mut at_edge, &vars, 0.01, Some(&world_edge));
    // friction = 4.0 * 2.0 (edgefriction) = 8.0; drop = 8.0 * 200.0 * 0.01 = 16.0 -> 184.0
    assert!((at_edge.velocity[0] - 184.0).abs() < 1e-4);
}

#[test]
fn golden_pm_check_velocity_scrubs_nan_inf_and_clamps() {
    let mut vel = [f32::NAN, f32::INFINITY, -5000.0];
    let mut origin = [f32::NEG_INFINITY, 10.0, f32::NAN];
    pm_check_velocity(&mut vel, &mut origin, 2000.0);
    assert_eq!(vel, [0.0, 0.0, -2000.0]);
    assert_eq!(origin, [0.0, 10.0, 0.0]);
}

#[test]
fn golden_pm_jump_impulse_exact() {
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        buttons: IN_JUMP,
        ..Default::default()
    };
    let mut state = PlayerState {
        on_ground: true,
        ..Default::default()
    };
    let dt = 0.01;
    pm_jump(&mut state, &cmd, &vars, dt);
    assert!(!state.on_ground);
    let expected_z = JUMP_IMPULSE - 0.5 * vars.gravity * dt;
    assert!((state.velocity[2] - expected_z).abs() < 1e-4);
}

#[test]
fn golden_movetype_noclip_and_water_and_fsm() {
    let world = FlatFloorWorld {
        floor_z: 0.0,
        water_z: Some(50.0),
        drop_off_x: None,
    };
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        forward_move: 250.0,
        buttons: IN_FORWARD,
        ..Default::default()
    };

    let mut noclip_state = PlayerState {
        origin: [0.0, 0.0, 10.0],
        move_type: MoveType::Noclip,
        ..Default::default()
    };
    GoldSrcMovementKernel.step_player(&mut noclip_state, &cmd, &vars, &world, 0.1);
    assert!((noclip_state.origin[0] - 25.0).abs() < 1e-4);

    let mut water_state = PlayerState {
        origin: [0.0, 0.0, 20.0],
        ..Default::default()
    };
    assert!(pm_check_water(&mut water_state, &world));
    assert_eq!(water_state.water_level, 3);

    let mut fsm = MovementFsm::new(water_state);
    let step = fsm.step(MovementStepInput {
        cmd: &cmd,
        vars: &vars,
        world: &world,
        dt: 0.01,
    });
    assert_eq!(step, Step::Yielded(MovementRegime::Water));

    // Also verify pm_player_move executes cleanly in water
    pm_player_move(&mut water_state, &cmd, &vars, 0.01, &world);
    assert!(water_state.velocity[0] > 0.0);
}

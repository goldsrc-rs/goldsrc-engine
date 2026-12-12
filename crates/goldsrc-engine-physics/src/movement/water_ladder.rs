//! Water, ladder, and noclip/spectator movement physics.

use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_formats_ir::{
    CONTENTS_EMPTY, CONTENTS_LAVA, CONTENTS_SLIME, CONTENTS_WATER, IN_BACK, IN_DUCK, IN_FORWARD,
    IN_JUMP, IN_MOVELEFT, IN_MOVERIGHT, MAX_CLIMB_SPEED, MoveVars, PLAYER_HULL_MIN_DUCKING,
    PLAYER_HULL_MIN_STANDING, PlayerCmd, PlayerState,
};

use super::accelerate::{cross, dot, length, normalize, pm_accelerate};
use super::step_slide::pm_fly_move;

/// Canonical ladder movement physics (ReGameDLL `PM_LadderMove`).
#[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
pub fn pm_ladder_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    ladder: &crate::trace::LadderContact,
    forward: [f32; 3],
    right: [f32; 3],
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) -> bool {
    // 1. Check if standing on solid ground at foot level
    let (hull_mins, _) = crate::trace::player_hull_bounds(state.active_hull());
    let floor = [
        state.origin[0],
        state.origin[1],
        state.origin[2] + hull_mins[2] - 1.0,
    ];
    let on_floor = world
        .test_player_position(floor, goldsrc_formats_ir::HULL_POINT)
        .is_some()
        || {
            let tr = world.trace_player_hull(state.origin, floor, state.active_hull());
            tr.fraction < 1.0 && tr.normal[2] >= 0.7
        };

    // 2. Jumping off the ladder: pushes directly away along the ladder normal
    if (cmd.buttons & IN_JUMP) != 0 {
        state.on_ladder = false;
        state.velocity = [
            ladder.normal[0] * 270.0,
            ladder.normal[1] * 270.0,
            ladder.normal[2] * 270.0,
        ];
        return true;
    }

    // 3. Movement speed scaling on ladder (max 200 u/s)
    let mut climb_speed = MAX_CLIMB_SPEED;
    if climb_speed > vars.maxspeed {
        climb_speed = vars.maxspeed;
    }

    let is_duck_active = (cmd.buttons & IN_DUCK) != 0 || state.in_duck || state.is_ducking;
    if is_duck_active {
        climb_speed *= vars.ducking_speed_multiplier;
    }

    let mut forward_val = 0.0f32;
    let mut right_val = 0.0f32;

    if (cmd.buttons & IN_BACK) != 0 || cmd.forward_move < 0.0 {
        forward_val -= climb_speed;
    }
    if (cmd.buttons & IN_FORWARD) != 0 || cmd.forward_move > 0.0 {
        forward_val += climb_speed;
    }
    if (cmd.buttons & IN_MOVELEFT) != 0 || cmd.side_move < 0.0 {
        right_val -= climb_speed;
    }
    if (cmd.buttons & IN_MOVERIGHT) != 0 || cmd.side_move > 0.0 {
        right_val += climb_speed;
    }

    if forward_val != 0.0 || right_val != 0.0 {
        // Desired velocity in view direction:
        // VectorScale(vpn, forward, velocity); VectorMA(velocity, right, v_right, velocity);
        let wish_vel = [
            forward[0] * forward_val + right[0] * right_val,
            forward[1] * forward_val + right[1] * right_val,
            forward[2] * forward_val + right[2] * right_val,
        ];

        // VectorClear(tmp); tmp[2] = 1;
        // CrossProduct(tmp, trace.plane.normal, perp); VectorNormalize(perp);
        let tmp = [0.0, 0.0, 1.0];
        let (perp, _) = normalize(cross(tmp, ladder.normal));

        // Decompose velocity into ladder plane:
        // normal = DotProduct(velocity, trace.plane.normal);
        let normal_comp = dot(wish_vel, ladder.normal);

        // VectorScale(trace.plane.normal, normal, cross);
        let cross_comp = [
            ladder.normal[0] * normal_comp,
            ladder.normal[1] * normal_comp,
            ladder.normal[2] * normal_comp,
        ];

        // VectorSubtract(velocity, cross, lateral);
        let lateral = [
            wish_vel[0] - cross_comp[0],
            wish_vel[1] - cross_comp[1],
            wish_vel[2] - cross_comp[2],
        ];

        // CrossProduct(trace.plane.normal, perp, tmp);
        // VectorMA(lateral, -normal, tmp, pmove->velocity);
        let tmp2 = cross(ladder.normal, perp);
        state.velocity = [
            lateral[0] - normal_comp * tmp2[0],
            lateral[1] - normal_comp * tmp2[1],
            lateral[2] - normal_comp * tmp2[2],
        ];

        // On ground moving away from the ladder:
        // if (onFloor && normal > 0) { VectorMA(pmove->velocity, MAX_CLIMB_SPEED, trace.plane.normal, pmove->velocity); }
        if on_floor && normal_comp > 0.0 {
            state.velocity[0] += MAX_CLIMB_SPEED * ladder.normal[0];
            state.velocity[1] += MAX_CLIMB_SPEED * ladder.normal[1];
            state.velocity[2] += MAX_CLIMB_SPEED * ladder.normal[2];
        }
    } else {
        state.velocity = [0.0, 0.0, 0.0];
    }

    // Fly move along ladder surface without applying gravity
    let active_hull = state.active_hull();
    pm_fly_move(
        &mut state.origin,
        &mut state.velocity,
        active_hull,
        dt,
        world,
    );

    false
}

/// Checks water immersion depth at feet, waist, and eyes (`PM_CheckWater`).
/// Returns `true` if the player is at least waist-deep (`water_level >= 2`).
pub fn pm_check_water(state: &mut PlayerState, world: &(impl WorldTrace + ?Sized)) -> bool {
    state.water_level = 0;
    state.water_type = CONTENTS_EMPTY;

    let mins_z = if state.is_ducking {
        PLAYER_HULL_MIN_DUCKING[2]
    } else {
        PLAYER_HULL_MIN_STANDING[2]
    };
    let maxs_z = if state.is_ducking {
        -PLAYER_HULL_MIN_DUCKING[2]
    } else {
        -PLAYER_HULL_MIN_STANDING[2]
    };

    let feet = [
        state.origin[0],
        state.origin[1],
        state.origin[2] + mins_z + 1.0,
    ];
    let cont = world.point_contents(feet);
    if matches!(cont, CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) {
        state.water_type = cont;
        state.water_level = 1;

        let height = maxs_z - mins_z;
        let waist = [
            state.origin[0],
            state.origin[1],
            state.origin[2] + mins_z + height * 0.5,
        ];
        if matches!(
            world.point_contents(waist),
            CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA
        ) {
            state.water_level = 2;
            let eyes = [
                state.origin[0],
                state.origin[1],
                state.origin[2] + state.view_height,
            ];
            if matches!(
                world.point_contents(eyes),
                CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA
            ) {
                state.water_level = 3;
            }
        }
    }

    state.water_level > 1
}

/// Free-flight noclip / spectator movement without world collisions (`PM_NoClip`).
pub fn pm_noclip_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    forward: [f32; 3],
    right: [f32; 3],
    dt: f32,
) {
    let mut wishvel = [
        forward[0] * cmd.forward_move + right[0] * cmd.side_move,
        forward[1] * cmd.forward_move + right[1] * cmd.side_move,
        forward[2] * cmd.forward_move + right[2] * cmd.side_move + cmd.up_move,
    ];
    let mut wishspeed = length(wishvel);
    if wishspeed > vars.maxspeed {
        let scale = vars.maxspeed / wishspeed;
        wishvel[0] *= scale;
        wishvel[1] *= scale;
        wishvel[2] *= scale;
        wishspeed = vars.maxspeed;
    }

    state.velocity = wishvel;
    let _ = wishspeed;
    state.origin[0] += state.velocity[0] * dt;
    state.origin[1] += state.velocity[1] * dt;
    state.origin[2] += state.velocity[2] * dt;
}

/// Underwater swimming movement (`PM_WaterMove`).
pub fn pm_water_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    forward: [f32; 3],
    right: [f32; 3],
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    let mut wishvel = [
        forward[0] * cmd.forward_move + right[0] * cmd.side_move,
        forward[1] * cmd.forward_move + right[1] * cmd.side_move,
        forward[2] * cmd.forward_move + right[2] * cmd.side_move,
    ];

    if cmd.forward_move == 0.0 && cmd.side_move == 0.0 && cmd.up_move == 0.0 {
        wishvel[2] -= 60.0;
    } else {
        wishvel[2] += cmd.up_move;
    }

    if (cmd.buttons & IN_JUMP) != 0 {
        wishvel[2] += 100.0;
    }

    let (wishdir, mut wishspeed) = normalize(wishvel);
    let max_water_speed = vars.maxspeed * 0.8;
    if wishspeed > max_water_speed {
        wishspeed = max_water_speed;
    }

    // Water friction
    let speed = length(state.velocity);
    if speed > 0.0 {
        let mut newspeed = speed - dt * speed * vars.waterfriction * state.surface_friction;
        if newspeed < 0.1 {
            newspeed = 0.0;
        }
        let scale = newspeed / speed;
        state.velocity[0] *= scale;
        state.velocity[1] *= scale;
        state.velocity[2] *= scale;
    }

    if wishspeed > 0.0 {
        pm_accelerate(
            &mut state.velocity,
            wishdir,
            wishspeed,
            vars.wateraccelerate,
            state.surface_friction,
            dt,
        );
    }

    let hull = state.active_hull();
    pm_fly_move(&mut state.origin, &mut state.velocity, hull, dt, world);
}

/// Water-jump exit impulse over ledges (`PM_WaterJump`).
pub fn pm_water_jump(
    state: &mut PlayerState,
    vars: &MoveVars,
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    if state.water_jump_time_ms <= 0.0 {
        return;
    }
    state.water_jump_time_ms = (state.water_jump_time_ms - dt * 1000.0).max(0.0);
    state.velocity[0] = state.water_jump_vel[0];
    state.velocity[1] = state.water_jump_vel[1];
    state.velocity[2] -= vars.gravity * vars.entgravity * dt;
    let hull = state.active_hull();
    pm_fly_move(&mut state.origin, &mut state.velocity, hull, dt, world);
}

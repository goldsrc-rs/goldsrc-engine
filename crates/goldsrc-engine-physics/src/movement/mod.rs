//! Tournament CS 1.6 Player Movement Engine (ReGameDLL standard).
//!
//! Implements deterministic 128 Hz player physics with full preservation of
//! Bunnyhop, Air Strafing, SGS, Double Duck, and step-climbing.

#![allow(clippy::float_cmp)]

mod accelerate;
mod step_slide;
#[cfg(test)]
mod tests;
mod water_ladder;

pub use accelerate::{
    angle_vectors, pm_accelerate, pm_air_accelerate, pm_check_velocity, pm_friction,
    pm_friction_with_world, pm_jump, pm_prevent_mega_bunny_jumping,
};
pub use step_slide::{
    HALF_HUMAN_HEIGHT, STUCK_MOVEDOWN, STUCK_MOVEUP, STUCK_TABLE, pm_air_move,
    pm_categorize_position, pm_check_stuck, pm_clip_velocity, pm_fix_player_crouch_stuck,
    pm_fly_move, pm_walk_move,
};
pub use water_ladder::{
    pm_check_water, pm_ladder_move, pm_noclip_move, pm_water_jump, pm_water_move,
};

use accelerate::scaled_cmd_for_duck;
use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_formats_ir::{
    FL_ONTRAIN, HULL_STANDING, IN_DUCK, IN_JUMP, MoveType, MoveVars, PLAYER_HULL_MIN_DUCKING,
    PLAYER_HULL_MIN_STANDING, PlayerCmd, PlayerState, TIME_TO_DUCK, VEC_VIEW_DUCKING,
    VEC_VIEW_STANDING,
};

/// Evaluates Hermite cubic ease-in/ease-out spline interpolation (`PM_SplineFraction`).
#[inline]
#[must_use]
pub fn pm_spline_fraction(value: f32, scale: f32) -> f32 {
    let v = (value * scale).clamp(0.0, 1.0);
    let v_sq = v * v;
    3.0 * v_sq - 2.0 * v_sq * v
}

/// Manages authentic GoldSrc ducking, Double Duck (`dd`), and SGS transitions (`PM_Duck`).
pub fn pm_duck(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    _vars: &MoveVars,
    _dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    let buttons_changed = state.old_buttons ^ cmd.buttons;
    let button_pressed = buttons_changed & cmd.buttons;

    if (cmd.buttons & IN_DUCK) != 0 {
        state.old_buttons |= IN_DUCK;
    } else {
        state.old_buttons &= !IN_DUCK;
    }

    if state.dead {
        return;
    }

    if (cmd.buttons & IN_DUCK) == 0 && !state.in_duck && !state.is_ducking {
        state.view_height = VEC_VIEW_STANDING;
        return;
    }

    if (cmd.buttons & IN_DUCK) != 0 {
        if (button_pressed & IN_DUCK) != 0 && !state.is_ducking {
            state.duck_time_ms = 1000.0;
            state.in_duck = true;
        }

        if state.in_duck {
            // Finish ducking immediately if 400ms duck spline is over or airborne
            if (state.duck_time_ms / 1000.0) <= (1.0 - TIME_TO_DUCK) || !state.on_ground {
                state.is_ducking = true;
                state.in_duck = false;
                state.view_height = VEC_VIEW_DUCKING;

                if state.on_ground {
                    state.origin[2] -= PLAYER_HULL_MIN_DUCKING[2] - PLAYER_HULL_MIN_STANDING[2];
                    pm_fix_player_crouch_stuck(state, STUCK_MOVEUP, world);
                    pm_categorize_position(state, world);
                }
            } else {
                let f_more = PLAYER_HULL_MIN_DUCKING[2] - PLAYER_HULL_MIN_STANDING[2];
                // Smooth cubic spline duck transition matching GoldSrc / ReGameDLL:
                // View height interpolates from VEC_VIEW_STANDING (17.0) down to (VEC_VIEW_DUCKING - 18.0) = -6.0
                // so when origin[2] drops by 18 units upon completion, net camera delta is zero.
                let time = 1.0 - state.duck_time_ms / 1000.0;
                let fraction = if time >= 0.0 {
                    pm_spline_fraction(time, 1.0 / TIME_TO_DUCK)
                } else {
                    0.0
                };
                state.view_height =
                    (VEC_VIEW_DUCKING - f_more) * fraction + VEC_VIEW_STANDING * (1.0 - fraction);
            }
        }
    } else {
        pm_unduck(state, world);
    }
}

/// Attempts to stand up from a crouch or quick-tap `in_duck` (`PM_UnDuck`, `mp_unduck_method = 0`).
pub fn pm_unduck(state: &mut PlayerState, world: &(impl WorldTrace + ?Sized)) {
    let mut new_origin = state.origin;
    if state.on_ground {
        new_origin[2] += PLAYER_HULL_MIN_DUCKING[2] - PLAYER_HULL_MIN_STANDING[2];
    }

    let clear = world
        .test_player_position(new_origin, HULL_STANDING)
        .is_none();

    if !clear {
        if state.is_ducking {
            // Obstructed by ceiling/archway overhead: stay ducked cleanly.
            state.is_ducking = true;
            state.in_duck = false;
            state.view_height = VEC_VIEW_DUCKING;
        } else {
            // Low ceiling prevents +18 DD hop while already standing: cancel tap without getting trapped.
            state.in_duck = false;
            state.duck_time_ms = 0.0;
            state.view_height = VEC_VIEW_STANDING;
        }
        return;
    }

    state.is_ducking = false;
    state.in_duck = false;
    state.view_height = VEC_VIEW_STANDING;
    state.duck_time_ms = 0.0;
    state.origin = new_origin;

    // Recategorize unconditionally after hull/origin lift (authentic DD/SGS transitions on_ground = false)
    pm_categorize_position(state, world);
}

/// Master single-tick player physics update (ReGameDLL `PM_PlayerMove`).
#[allow(clippy::too_many_lines)]
pub fn pm_player_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    if state.dead {
        return;
    }

    pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);

    // Reset surface friction modifier each frame (ReGameDLL pmove->friction = 1.0f)
    state.surface_friction = 1.0;

    // Update view direction vectors
    state.angles = cmd.view_angles;
    let (forward, right, _up) = angle_vectors(state.angles);

    // Non-walk MoveType dispatch
    match state.move_type {
        MoveType::Noclip | MoveType::Spectator => {
            pm_noclip_move(state, cmd, vars, forward, right, dt);
            pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
            state.old_buttons = cmd.buttons;
            return;
        }
        MoveType::Toss => {
            state.velocity[2] -= vars.gravity * vars.entgravity * dt;
            let hull = state.active_hull();
            pm_fly_move(&mut state.origin, &mut state.velocity, hull, dt, world);
            pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
            state.old_buttons = cmd.buttons;
            return;
        }
        MoveType::Fly => {
            let wishvel = [
                forward[0] * cmd.forward_move + right[0] * cmd.side_move,
                forward[1] * cmd.forward_move + right[1] * cmd.side_move,
                forward[2] * cmd.forward_move + right[2] * cmd.side_move + cmd.up_move,
            ];
            let (wishdir, wishspeed) = accelerate::normalize(wishvel);
            pm_friction_with_world::<dyn WorldTrace>(state, vars, dt, None);
            pm_accelerate(
                &mut state.velocity,
                wishdir,
                wishspeed.min(vars.maxspeed),
                vars.accelerate,
                state.surface_friction,
                dt,
            );
            let hull = state.active_hull();
            pm_fly_move(&mut state.origin, &mut state.velocity, hull, dt, world);
            pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
            state.old_buttons = cmd.buttons;
            return;
        }
        MoveType::Walk => {}
    }

    // 0. Always test and unstick player (PM_CheckStuck)
    if pm_check_stuck(state, world) {
        return;
    }

    // Authentic GoldSrc PM_DropPunchAngle
    let punch_len = (state.punch_angle[0].powi(2)
        + state.punch_angle[1].powi(2)
        + state.punch_angle[2].powi(2))
    .sqrt();
    if punch_len > 0.0 {
        let new_len = (punch_len - (10.0 + punch_len * 0.5) * dt).max(0.0);
        let scale = new_len / punch_len;
        state.punch_angle[0] *= scale;
        state.punch_angle[1] *= scale;
        state.punch_angle[2] *= scale;
    }

    // 1. Decrement timers
    let dt_ms = dt * 1000.0;
    if state.duck_time_ms > 0.0 {
        state.duck_time_ms = (state.duck_time_ms - dt_ms).max(0.0);
    }
    if state.jump_penalty_ms > 0.0 {
        state.jump_penalty_ms = (state.jump_penalty_ms - dt_ms).max(0.0);
    }
    if state.step_sound_time_ms > 0.0 {
        state.step_sound_time_ms = (state.step_sound_time_ms - dt_ms).max(0.0);
    }

    // 2. Water check & water-jump
    let in_deep_water = pm_check_water(state, world);
    if state.water_jump_time_ms > 0.0 {
        pm_water_jump(state, vars, dt, world);
        pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
        state.old_buttons = cmd.buttons;
        return;
    }

    // 3. Ladder detection (only when alive and not on a train)
    let ladder_contact = if !state.dead && (state.flags & FL_ONTRAIN) == 0 {
        world.find_ladder(state.origin, state.active_hull())
    } else {
        None
    };
    if let Some(ladder) = ladder_contact {
        let effective_cmd = scaled_cmd_for_duck(state, cmd, vars);
        pm_duck(state, cmd, vars, dt, world);
        let jumped_off = pm_ladder_move(
            state,
            &effective_cmd,
            vars,
            &ladder,
            forward,
            right,
            dt,
            world,
        );
        if jumped_off {
            state.on_ladder = false;
            state.on_ground = false;
            state.velocity[2] -= vars.gravity * 0.5 * dt;
            pm_air_move(state, &effective_cmd, vars, forward, right, dt, world);
            pm_categorize_position(state, world);
            state.velocity[2] -= vars.gravity * 0.5 * dt;
            if state.on_ground {
                state.velocity[2] = 0.0;
            }
            pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
            state.old_buttons = cmd.buttons;
            return;
        }

        state.on_ladder = true;
        state.on_ground = false;
        pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
        state.old_buttons = cmd.buttons;
        return;
    }

    state.on_ladder = false;

    // 4. Ground detection
    state.old_onground = state.on_ground;
    pm_categorize_position(state, world);

    if !state.on_ground {
        state.fall_velocity = -state.velocity[2];
    }

    // 5. Ducking logic
    let effective_cmd = scaled_cmd_for_duck(state, cmd, vars);
    pm_duck(state, cmd, vars, dt, world);

    if in_deep_water {
        pm_water_move(state, &effective_cmd, vars, forward, right, dt, world);
        pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);
        state.old_buttons = cmd.buttons;
        return;
    }

    // 6. Half-step Velocity Verlet gravity
    state.velocity[2] -= vars.gravity * vars.entgravity * 0.5 * dt;

    // 7. Jump input
    if (cmd.buttons & IN_JUMP) != 0 {
        pm_jump(state, &effective_cmd, vars, dt);
    } else {
        state.old_buttons &= !IN_JUMP;
    }

    // 8. Friction & Movement
    if state.on_ground {
        state.velocity[2] = 0.0;
        pm_friction_with_world(state, vars, dt, Some(world));
        pm_walk_move(state, &effective_cmd, vars, forward, right, dt, world);
    } else {
        pm_air_move(state, &effective_cmd, vars, forward, right, dt, world);
    }

    // 9. Re-categorize position after move
    pm_categorize_position(state, world);

    // 10. Second half-step Velocity Verlet gravity
    state.velocity[2] -= vars.gravity * vars.entgravity * 0.5 * dt;

    if state.on_ground {
        state.velocity[2] = 0.0;
        if state.fall_velocity >= 360.0 {
            let excess = state.fall_velocity - 360.0;
            state.punch_angle[0] = (excess * 0.008).min(6.0);
            state.punch_angle[2] = (excess * 0.006).min(4.0);
            state.step_sound_time_ms = 300.0;
        }
        state.fall_velocity = 0.0;
    }

    // 11. Check velocity bounds and NaN/Inf safety (PM_CheckVelocity)
    pm_check_velocity(&mut state.velocity, &mut state.origin, vars.maxvelocity);

    // 12. Update buttons
    state.old_buttons = cmd.buttons;
}

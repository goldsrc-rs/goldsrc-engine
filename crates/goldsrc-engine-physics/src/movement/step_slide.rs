//! Collision sliding, step-up/down walking, air movement, and stuck resolution.

use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_formats_ir::{IN_SPEED, MoveVars, PlayerCmd, PlayerState, STOP_EPSILON};

use super::accelerate::{cross, dot, length, normalize, pm_accelerate, pm_air_accelerate};

pub const HALF_HUMAN_HEIGHT: i32 = 18;
pub const STUCK_MOVEUP: f32 = 1.0;
pub const STUCK_MOVEDOWN: f32 = -1.0;

/// Authentic 54-offset position nudge table from ReGameDLL `rgv3tStuckTable`.
/// Consists of micro-nudges (+/- 0.125) and macro moves (+/- 2.0 XY, +1.0/+6.0 Z).
pub const STUCK_TABLE: [[f32; 3]; 54] = [
    [0.0, 0.0, -0.125],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 0.125],
    [0.0, -0.125, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 0.125, 0.0],
    [-0.125, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.125, 0.0, 0.0],
    [-0.125, -0.125, -0.125],
    [-0.125, -0.125, 0.125],
    [-0.125, 0.125, -0.125],
    [-0.125, 0.125, 0.125],
    [0.125, -0.125, -0.125],
    [0.125, -0.125, 0.125],
    [0.125, 0.125, -0.125],
    [0.125, 0.125, 0.125],
    [0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, 6.0],
    [0.0, -2.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 2.0, 0.0],
    [-2.0, 0.0, 0.0],
    [0.0, 0.0, 0.0],
    [2.0, 0.0, 0.0],
    [-2.0, -2.0, 0.0],
    [-2.0, 0.0, 0.0],
    [-2.0, 2.0, 0.0],
    [0.0, -2.0, 0.0],
    [0.0, 0.0, 0.0],
    [0.0, 2.0, 0.0],
    [2.0, -2.0, 0.0],
    [2.0, 0.0, 0.0],
    [2.0, 2.0, 0.0],
    [-2.0, -2.0, 1.0],
    [-2.0, 0.0, 1.0],
    [-2.0, 2.0, 1.0],
    [0.0, -2.0, 1.0],
    [0.0, 0.0, 1.0],
    [0.0, 2.0, 1.0],
    [2.0, -2.0, 1.0],
    [2.0, 0.0, 1.0],
    [2.0, 2.0, 1.0],
    [-2.0, -2.0, 6.0],
    [-2.0, 0.0, 6.0],
    [-2.0, 2.0, 6.0],
    [0.0, -2.0, 6.0],
    [0.0, 0.0, 6.0],
    [0.0, 2.0, 6.0],
    [2.0, -2.0, 6.0],
    [2.0, 0.0, 6.0],
    [2.0, 2.0, 6.0],
    [0.0, 0.0, 0.0],
];

/// Reflects incoming velocity along a collision surface plane normal (`PM_ClipVelocity`).
#[must_use]
pub fn pm_clip_velocity(in_vel: [f32; 3], normal: [f32; 3], overbounce: f32) -> ([f32; 3], u32) {
    let mut blocked = 0u32;
    if normal[2] > 0.0 {
        blocked |= 0x01; // floor
    }
    if normal[2].abs() < 1e-4 {
        blocked |= 0x02; // step or wall
    }

    let backoff = dot(in_vel, normal) * overbounce;
    let mut out = [0.0; 3];

    for i in 0..3 {
        let change = in_vel[i] - normal[i] * backoff;
        if change > -STOP_EPSILON && change < STOP_EPSILON {
            out[i] = 0.0;
        } else {
            out[i] = change;
        }
    }

    (out, blocked)
}

/// Probes 2 units downward to categorize whether player is on a walkable floor (`PM_CategorizePosition`).
pub fn pm_categorize_position(state: &mut PlayerState, world: &(impl WorldTrace + ?Sized)) {
    // If shooting upward rapidly, definitely not on ground
    if state.velocity[2] > 180.0 {
        state.on_ground = false;
        return;
    }

    let point = [state.origin[0], state.origin[1], state.origin[2] - 2.0];
    let tr = world.trace_player_hull(state.origin, point, state.active_hull());

    if tr.fraction == 1.0 || tr.normal[2] < 0.7 {
        // In the air or floor slope too steep (>45 degrees)
        state.on_ground = false;
    } else {
        state.on_ground = true;
        if !tr.start_solid && !tr.all_solid {
            state.origin = tr.endpos;
        }
    }
}

/// Multi-plane sliding movement over a single physical tick (`PM_FlyMove`).
pub fn pm_fly_move(
    origin: &mut [f32; 3],
    velocity: &mut [f32; 3],
    hull_idx: u32,
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) -> u32 {
    const MAX_CLIP_PLANES: usize = 5;
    let mut planes = [[0.0f32; 3]; MAX_CLIP_PLANES];
    let mut numplanes = 0;
    let mut original_velocity = *velocity;
    let primal_velocity = *velocity;
    let mut time_left = dt;
    let mut blocked = 0u32;
    let mut all_fraction = 0.0f32;

    for _bump in 0..4 {
        if velocity[0] == 0.0 && velocity[1] == 0.0 && velocity[2] == 0.0 {
            break;
        }

        let end = [
            origin[0] + velocity[0] * time_left,
            origin[1] + velocity[1] * time_left,
            origin[2] + velocity[2] * time_left,
        ];

        let tr = world.trace_player_hull(*origin, end, hull_idx);
        all_fraction += tr.fraction;

        if tr.all_solid {
            *velocity = [0.0; 3];
            return 4;
        }

        if tr.fraction > 0.0 {
            *origin = tr.endpos;
            original_velocity = *velocity;
            numplanes = 0;
        }

        if tr.fraction == 1.0 {
            break;
        }

        if tr.normal[2] > 0.7 {
            blocked |= 0x01; // floor
        }
        if tr.normal[2].abs() < 1e-4 {
            blocked |= 0x02; // wall
        }

        time_left -= time_left * tr.fraction;

        if numplanes >= MAX_CLIP_PLANES {
            *velocity = [0.0; 3];
            break;
        }

        planes[numplanes] = tr.normal;
        numplanes += 1;

        // Authentic GoldSrc PM_FlyMove single-plane slide/surf reflection:
        // Update original_velocity along the plane so successive bumps on curved brush hulls
        // (such as pipes or surf ramps) smoothly maintain tangential slide velocity instead of stopping dead.
        if numplanes == 1 {
            let (clipped, _) = pm_clip_velocity(original_velocity, planes[0], 1.0);
            *velocity = clipped;
            original_velocity = clipped;
        } else {
            let mut i = 0;
            while i < numplanes {
                let (clipped, _) = pm_clip_velocity(original_velocity, planes[i], 1.0);
                *velocity = clipped;

                let mut j = 0;
                while j < numplanes {
                    if j != i && dot(*velocity, planes[j]) < 0.0 {
                        break;
                    }
                    j += 1;
                }

                if j == numplanes {
                    break;
                }
                i += 1;
            }

            if i == numplanes {
                if numplanes != 2 {
                    *velocity = [0.0; 3];
                    break;
                }

                let dir = cross(planes[0], planes[1]);
                let d = dot(dir, *velocity);
                velocity[0] = dir[0] * d;
                velocity[1] = dir[1] * d;
                velocity[2] = dir[2] * d;
            }

            if dot(*velocity, primal_velocity) <= 0.0 {
                *velocity = [0.0; 3];
                break;
            }
        }
    }

    if all_fraction == 0.0 {
        *velocity = [0.0; 3];
    }

    blocked
}

/// Executes ground walking and automatic step-up / step-down climbing (`PM_WalkMove`).
pub fn pm_walk_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    forward: [f32; 3],
    right: [f32; 3],
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    // Jump stamina penalty (fuser2) slows horizontal speed
    if state.jump_penalty_ms > 0.0 {
        let ratio = (100.0 - state.jump_penalty_ms * 0.001 * 19.0) * 0.01;
        state.velocity[0] *= ratio;
        state.velocity[1] *= ratio;
    }

    // Zero out Z components of forward and right vectors for ground movement
    let (f, _) = normalize([forward[0], forward[1], 0.0]);
    let (r, _) = normalize([right[0], right[1], 0.0]);

    let mut fmove = cmd.forward_move;
    let mut smove = cmd.side_move;

    // Client-side +speed (`IN_SPEED`) walk scaling; ducking scale (0.333) is applied in `pm_player_move` / `pm_duck`.
    if (cmd.buttons & IN_SPEED) != 0 {
        fmove *= vars.walking_speed_multiplier;
        smove *= vars.walking_speed_multiplier;
    }

    let wishvel = [
        f[0] * fmove + r[0] * smove,
        f[1] * fmove + r[1] * smove,
        0.0,
    ];

    let (wishdir, mut wishspeed) = normalize(wishvel);

    if wishspeed > vars.maxspeed {
        wishspeed = vars.maxspeed;
    }

    state.velocity[2] = 0.0;
    pm_accelerate(
        &mut state.velocity,
        wishdir,
        wishspeed,
        vars.accelerate,
        state.surface_friction,
        dt,
    );
    state.velocity[2] = 0.0;

    let spd = length(state.velocity);
    if spd < 1.0 {
        state.velocity = [0.0; 3];
        return;
    }

    let original = state.origin;
    let original_vel = state.velocity;

    // First try moving directly to destination horizontally
    let dest = [
        state.origin[0] + state.velocity[0] * dt,
        state.origin[1] + state.velocity[1] * dt,
        state.origin[2],
    ];

    let trace = world.trace_player_hull(state.origin, dest, state.active_hull());
    if trace.fraction == 1.0 {
        state.origin = trace.endpos;
        return;
    }

    // Direct move hit an obstacle. Try step slide move:
    // Option A: Slide on the ground
    let mut down = original;
    let mut down_vel = original_vel;
    pm_fly_move(&mut down, &mut down_vel, state.active_hull(), dt, world);

    // Option B: Step up by stepsize, slide forward, then step down
    state.origin = original;
    state.velocity = original_vel;

    let step_dest = [
        state.origin[0],
        state.origin[1],
        state.origin[2] + vars.stepsize,
    ];
    let step_tr = world.trace_player_hull(state.origin, step_dest, state.active_hull());
    if !step_tr.start_solid && !step_tr.all_solid {
        state.origin = step_tr.endpos;
    }

    let active_hull = state.active_hull();
    pm_fly_move(
        &mut state.origin,
        &mut state.velocity,
        active_hull,
        dt,
        world,
    );

    let down_dest = [
        state.origin[0],
        state.origin[1],
        state.origin[2] - vars.stepsize,
    ];
    let down_tr = world.trace_player_hull(state.origin, down_dest, state.active_hull());

    let mut use_down = false;
    if down_tr.fraction < 1.0 && down_tr.normal[2] < 0.7 {
        use_down = true;
    } else if !down_tr.start_solid && !down_tr.all_solid {
        state.origin = down_tr.endpos;
    }

    // Compare distance moved: take whichever path went farther horizontally
    let down_dist = (down[0] - original[0]).powi(2) + (down[1] - original[1]).powi(2);
    let up_dist = (state.origin[0] - original[0]).powi(2) + (state.origin[1] - original[1]).powi(2);

    if use_down || down_dist > up_dist {
        state.origin = down;
        state.velocity = down_vel;
    }
}

/// Executes mid-air physics and strafing (`PM_AirMove`).
pub fn pm_air_move(
    state: &mut PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
    forward: [f32; 3],
    right: [f32; 3],
    dt: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    let (f, _) = normalize([forward[0], forward[1], 0.0]);
    let (r, _) = normalize([right[0], right[1], 0.0]);

    let wishvel = [
        f[0] * cmd.forward_move + r[0] * cmd.side_move,
        f[1] * cmd.forward_move + r[1] * cmd.side_move,
        0.0,
    ];

    let (wishdir, mut wishspeed) = normalize(wishvel);
    if wishspeed > vars.maxspeed {
        wishspeed = vars.maxspeed;
    }

    pm_air_accelerate(
        &mut state.velocity,
        wishdir,
        wishspeed,
        vars.airaccelerate,
        dt,
    );

    let active_hull = state.active_hull();
    pm_fly_move(
        &mut state.origin,
        &mut state.velocity,
        active_hull,
        dt,
        world,
    );
}

/// Tests player position against solid geometry and tries all 54 multi-axis offsets from `STUCK_TABLE`.
/// Returns `false` if the player is free (or successfully unstuck), or `true` if permanently trapped.
pub fn pm_check_stuck(state: &mut PlayerState, world: &(impl WorldTrace + ?Sized)) -> bool {
    let hull = state.active_hull();
    if world.test_player_position(state.origin, hull).is_none() {
        return false;
    }

    for offset in &STUCK_TABLE {
        let test_pos = [
            state.origin[0] + offset[0],
            state.origin[1] + offset[1],
            state.origin[2] + offset[2],
        ];
        if world.test_player_position(test_pos, hull).is_none() {
            state.origin = test_pos;
            return false;
        }
    }

    true
}

/// Resolves player collision penetration when ducking or standing near walls/bevels (`PM_FixPlayerCrouchStuck`).
pub fn pm_fix_player_crouch_stuck(
    state: &mut PlayerState,
    direction: f32,
    world: &(impl WorldTrace + ?Sized),
) {
    let hull = state.active_hull();
    if world.test_player_position(state.origin, hull).is_none() {
        return;
    }

    let test_origin = state.origin;
    for _ in 0..HALF_HUMAN_HEIGHT {
        state.origin[2] += direction;
        if world.test_player_position(state.origin, hull).is_none() {
            return;
        }
    }

    state.origin = test_origin;
}

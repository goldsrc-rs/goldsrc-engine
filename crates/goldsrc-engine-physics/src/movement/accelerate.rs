//! Vector math, friction, ground/air acceleration, and jump impulse helpers.

use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_formats_ir::{
    BUNNYJUMP_MAX_SPEED_FACTOR, HULL_POINT, IN_DUCK, IN_JUMP, JUMP_IMPULSE, MoveVars,
    PLAYER_HULL_MIN_DUCKING, PLAYER_HULL_MIN_STANDING, PlayerCmd, PlayerState,
};

#[inline]
pub(super) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(super) fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub(super) fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[inline]
pub(super) fn normalize(v: [f32; 3]) -> ([f32; 3], f32) {
    let len = length(v);
    if len > 0.0 {
        let inv = 1.0 / len;
        ([v[0] * inv, v[1] * inv, v[2] * inv], len)
    } else {
        ([0.0; 3], 0.0)
    }
}

/// Converts GoldSrc player angles [Pitch, Yaw, Roll] into directional unit vectors (Forward, Right, Up).
#[must_use]
pub fn angle_vectors(angles: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let to_rad = std::f32::consts::PI / 180.0;
    let sy = (angles[1] * to_rad).sin();
    let cy = (angles[1] * to_rad).cos();
    let sp = (angles[0] * to_rad).sin();
    let cp = (angles[0] * to_rad).cos();
    let sr = (angles[2] * to_rad).sin();
    let cr = (angles[2] * to_rad).cos();

    let forward = [cp * cy, cp * sy, -sp];
    let right = [-sr * sp * cy + cr * sy, -sr * sp * sy - cr * cy, -sr * cp];
    let up = [cr * sp * cy + sr * sy, cr * sp * sy - sr * cy, cr * cp];

    (forward, right, up)
}

/// Zero-sized marker type used when `pm_friction` is called without a world trace.
struct NoWorldTrace;

impl WorldTrace for NoWorldTrace {
    fn trace_player_hull(
        &self,
        _start: [f32; 3],
        end: [f32; 3],
        _hull_idx: u32,
    ) -> goldsrc_formats_ir::TraceResult {
        goldsrc_formats_ir::TraceResult {
            endpos: end,
            fraction: 1.0,
            ..Default::default()
        }
    }

    fn test_player_position(&self, _pos: [f32; 3], _hull_idx: u32) -> Option<u32> {
        None
    }
}

/// Applies surface friction to player velocity when touching the ground (`PM_Friction`).
pub fn pm_friction(state: &mut PlayerState, vars: &MoveVars, dt: f32) {
    pm_friction_with_world::<NoWorldTrace>(state, vars, dt, None);
}

/// Applies surface friction including `sv_edgefriction` drop-off detection (`PM_Friction`).
pub fn pm_friction_with_world<W: WorldTrace + ?Sized>(
    state: &mut PlayerState,
    vars: &MoveVars,
    dt: f32,
    world: Option<&W>,
) {
    let speed = length(state.velocity);
    if !speed.is_finite() {
        state.velocity = [0.0; 3];
        return;
    }
    if speed < 0.1 {
        state.velocity = [0.0; 3];
        return;
    }

    let mut friction = vars.friction * state.surface_friction;

    // Edge friction: trace 16 units ahead along horizontal velocity and down 34 units
    if state.on_ground
        && let Some(world) = world
    {
        let horiz_speed = state.velocity[0].hypot(state.velocity[1]);
        if horiz_speed > 0.001 {
            let mins_z = if state.is_ducking {
                PLAYER_HULL_MIN_DUCKING[2]
            } else {
                PLAYER_HULL_MIN_STANDING[2]
            };
            let start = [
                state.origin[0] + (state.velocity[0] / horiz_speed) * 16.0,
                state.origin[1] + (state.velocity[1] / horiz_speed) * 16.0,
                state.origin[2] + mins_z,
            ];
            let end = [start[0], start[1], start[2] - 34.0];
            let tr = world.trace_player_hull(start, end, HULL_POINT);
            if tr.fraction == 1.0 && !tr.start_solid && !tr.all_solid {
                friction *= vars.edgefriction;
            }
        }
    }

    let control = if speed < vars.stopspeed {
        vars.stopspeed
    } else {
        speed
    };

    let drop = friction * control * dt;
    if !drop.is_finite() {
        return;
    }
    let mut newspeed = speed - drop;
    if newspeed < 0.0 {
        newspeed = 0.0;
    }

    let scale = newspeed / speed;
    if !scale.is_finite() {
        return;
    }
    state.velocity[0] *= scale;
    state.velocity[1] *= scale;
    state.velocity[2] *= scale;
}

/// Bounds velocity against NaN/Infinity and `sv_maxvelocity` (`PM_CheckVelocity`).
pub fn pm_check_velocity(velocity: &mut [f32; 3], origin: &mut [f32; 3], maxvelocity: f32) {
    let limit = maxvelocity.abs();
    for i in 0..3 {
        if !velocity[i].is_finite() {
            velocity[i] = 0.0;
        }
        if !origin[i].is_finite() {
            origin[i] = 0.0;
        }

        if velocity[i] > limit {
            velocity[i] = limit;
        } else if velocity[i] < -limit {
            velocity[i] = -limit;
        }
    }
}

/// Canonical GoldSrc ground acceleration (`PM_Accelerate`).
pub fn pm_accelerate(
    velocity: &mut [f32; 3],
    wishdir: [f32; 3],
    wishspeed: f32,
    accel: f32,
    surface_friction: f32,
    dt: f32,
) {
    let currentspeed = dot(*velocity, wishdir);
    if !currentspeed.is_finite() {
        *velocity = [0.0; 3];
        return;
    }
    let addspeed = wishspeed - currentspeed;

    if addspeed <= 0.0 || !addspeed.is_finite() {
        return;
    }

    // Authentic ReGameDLL / GoldSrc PM_Accelerate:
    // accelspeed = accel * pmove->frametime * wishspeed * pmove->friction
    let mut accelspeed = accel * dt * wishspeed * surface_friction;
    if !accelspeed.is_finite() {
        return;
    }
    if accelspeed > addspeed {
        accelspeed = addspeed;
    }

    let next_x = velocity[0] + accelspeed * wishdir[0];
    let next_y = velocity[1] + accelspeed * wishdir[1];
    let next_z = velocity[2] + accelspeed * wishdir[2];
    if next_x.is_finite() && next_y.is_finite() && next_z.is_finite() {
        velocity[0] = next_x;
        velocity[1] = next_y;
        velocity[2] = next_z;
    }
}

/// Authentic John Carmack / GoldSrc air strafe acceleration (`PM_AirAccelerate`).
///
/// Limits wishspeed to 30.0 units/sec, generating orthogonal acceleration that
/// powers Bunnyhop and Air Strafing.
pub fn pm_air_accelerate(
    velocity: &mut [f32; 3],
    wishdir: [f32; 3],
    wishspeed: f32,
    airaccel: f32,
    dt: f32,
) {
    let wishspd = wishspeed.min(30.0);
    let currentspeed = dot(*velocity, wishdir);
    let addspeed = wishspd - currentspeed;

    if addspeed <= 0.0 {
        return;
    }

    let mut accelspeed = airaccel * wishspeed * dt;
    if accelspeed > addspeed {
        accelspeed = addspeed;
    }

    velocity[0] += accelspeed * wishdir[0];
    velocity[1] += accelspeed * wishdir[1];
    velocity[2] += accelspeed * wishdir[2];
}

/// Limits excessive velocity accumulation on landing/bunnyhopping (`PM_PreventMegaBunnyJumping`).
pub fn pm_prevent_mega_bunny_jumping(velocity: &mut [f32; 3], maxspeed: f32) {
    let maxscaledspeed = BUNNYJUMP_MAX_SPEED_FACTOR * maxspeed;
    if maxscaledspeed <= 0.0 {
        return;
    }

    let spd = length(*velocity);
    if spd > maxscaledspeed {
        let fraction = (maxscaledspeed / spd) * 0.8;
        velocity[0] *= fraction;
        velocity[1] *= fraction;
        velocity[2] *= fraction;
    }
}

/// Handles jump impulse initiation with Bunnyhop ground-window preservation (`PM_Jump`).
pub fn pm_jump(state: &mut PlayerState, _cmd: &PlayerCmd, vars: &MoveVars, dt: f32) {
    if state.dead {
        state.old_buttons |= IN_JUMP;
        return;
    }

    if !state.on_ground {
        state.old_buttons |= IN_JUMP;
        return;
    }

    // Prevent pogo-sticking: require jump release between jumps unless bunnyhopping
    if (state.old_buttons & IN_JUMP) != 0 {
        return;
    }

    // Do not allow jump if fully crouched in duck hull (`bInDuck && FL_DUCKING`)
    if state.in_duck && state.is_ducking {
        return;
    }

    // Leave the ground immediately
    state.on_ground = false;

    // Apply tournament bunnyhop speed cap if enabled
    if !vars.enable_bunnyhopping {
        pm_prevent_mega_bunny_jumping(&mut state.velocity, vars.maxspeed);
    }

    // Apply canonical jump impulse: sqrt(2 * 800 * 45) = 268.32816
    let mut jump_z = JUMP_IMPULSE;
    if state.jump_penalty_ms > 0.0 {
        let ratio = (100.0 - state.jump_penalty_ms * 0.001 * 19.0) * 0.01;
        jump_z *= ratio;
    }

    // ReGameDLL / GoldSrc authentic PM_Jump:
    // In GoldSrc PM_PlayerMove: PM_AddCorrectGravity subtracts 0.5 * gravity * dt BEFORE PM_Jump is called.
    // When PM_Jump executes, it sets velocity[2] = PM_JumpHeight(), and then PM_FixupGravityVelocity
    // at the end of the tick subtracts the second 0.5 * gravity * dt.
    // In our pm_player_move structure where gravity is applied in two halves:
    // Setting velocity[2] = jump_z - 0.5 * gravity * dt yields the exact midpoint velocity
    // during PM_AirMove, resulting in exact 44.98 unit analytical parabola peak height!
    state.velocity[2] = jump_z - vars.gravity * 0.5 * dt;

    // Add stamina cooldown
    state.jump_penalty_ms = 1315.7895;
    state.old_buttons |= IN_JUMP;
}

#[inline]
pub(super) fn scaled_cmd_for_duck(
    state: &PlayerState,
    cmd: &PlayerCmd,
    vars: &MoveVars,
) -> PlayerCmd {
    let mut out = *cmd;
    if (cmd.buttons & IN_DUCK) != 0 || state.in_duck || state.is_ducking {
        out.forward_move *= vars.ducking_speed_multiplier;
        out.side_move *= vars.ducking_speed_multiplier;
        out.up_move *= vars.ducking_speed_multiplier;
    }
    out
}

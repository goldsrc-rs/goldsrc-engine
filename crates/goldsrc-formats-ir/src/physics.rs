//! Unified spatial, kinematics, and player movement Intermediate Representation (SSOT).

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Hull index 0: Point / Ray trace.
pub const HULL_POINT: u32 = 0;
/// Hull index 1: Standing Player (32x32x72).
pub const HULL_STANDING: u32 = 1;
/// Hull index 2: Large / Monster (64x64x64).
pub const HULL_LARGE: u32 = 2;
/// Hull index 3: Ducking Player (32x32x36).
pub const HULL_DUCKING: u32 = 3;

/// Standing player bounding box half-extents relative to origin (origin at player waist).
pub const PLAYER_HULL_MIN_STANDING: [f32; 3] = [-16.0, -16.0, -36.0];
pub const PLAYER_HULL_MAX_STANDING: [f32; 3] = [16.0, 16.0, 36.0];

/// Ducking player bounding box half-extents relative to origin.
pub const PLAYER_HULL_MIN_DUCKING: [f32; 3] = [-16.0, -16.0, -18.0];
pub const PLAYER_HULL_MAX_DUCKING: [f32; 3] = [16.0, 16.0, 18.0];

/// Eye view height offsets (Z) from player center origin.
pub const VEC_VIEW_STANDING: f32 = 17.0;
pub const VEC_VIEW_DUCKING: f32 = 12.0;

/// Standard GoldSrc duck transition duration in seconds (400 ms).
pub const TIME_TO_DUCK: f32 = 0.4;

/// Tournament-grade sub-tick physics rate (128 Hz).
pub const SUBTICK_HZ: f32 = 128.0;
/// Delta time for one fixed sub-tick (exactly 7.8125 ms).
pub const FIXED_DT: f32 = 1.0 / SUBTICK_HZ;

/// Stop epsilon for zero-crossing detection.
pub const STOP_EPSILON: f32 = 0.1;

/// Standard CS 1.6 jump height impulse: `sqrt(2.0 * 800.0 * 45.0)`.
pub const JUMP_IMPULSE: f32 = 268.328_16;

/// Maximum speed factor when bunny hopping (1.2x maxspeed).
pub const BUNNYJUMP_MAX_SPEED_FACTOR: f32 = 1.2;

/// Maximum ladder climb speed in GoldSrc / CS 1.6 (`MAX_CLIMB_SPEED`).
pub const MAX_CLIMB_SPEED: f32 = 200.0;

/// Crouch speed multiplier in GoldSrc / CS 1.6 (`PLAYER_DUCKING_MULTIPLIER`).
pub const PLAYER_DUCKING_MULTIPLIER: f32 = 0.333;

/// GoldSrc BSP leaf contents constants.
pub const CONTENTS_EMPTY: i32 = -1;
pub const CONTENTS_SOLID: i32 = -2;
pub const CONTENTS_WATER: i32 = -3;
pub const CONTENTS_SLIME: i32 = -4;
pub const CONTENTS_LAVA: i32 = -5;
pub const CONTENTS_LADDER: i32 = -16;

/// GoldSrc entity flags (`FL_*`).
pub const FL_ONGROUND: u32 = 1 << 9;
pub const FL_WATERJUMP: u32 = 1 << 11;
pub const FL_ONTRAIN: u32 = 1 << 12;
pub const FL_DUCKING: u32 = 1 << 14;

/// Movement input button bitflags matching GoldSrc `cmd.buttons`.
pub const IN_ATTACK: u32 = 1 << 0;
pub const IN_JUMP: u32 = 1 << 1;
pub const IN_DUCK: u32 = 1 << 2;
pub const IN_FORWARD: u32 = 1 << 3;
pub const IN_BACK: u32 = 1 << 4;
pub const IN_USE: u32 = 1 << 5;
pub const IN_CANCEL: u32 = 1 << 6;
pub const IN_LEFT: u32 = 1 << 7;
pub const IN_RIGHT: u32 = 1 << 8;
pub const IN_MOVELEFT: u32 = 1 << 9;
pub const IN_MOVERIGHT: u32 = 1 << 10;
pub const IN_ATTACK2: u32 = 1 << 11;
pub const IN_RUN: u32 = 1 << 12;
pub const IN_RELOAD: u32 = 1 << 13;
pub const IN_ALT1: u32 = 1 << 14;
pub const IN_SCORE: u32 = 1 << 15;
pub const IN_SPEED: u32 = 1 << 16;
pub const IN_WALK: u32 = 1 << 17;

/// Cache-line aligned (64-byte) linear & angular kinematics snapshot.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct KinematicsIr {
    /// World origin in GoldSrc coordinate space `(X=Right, Y=Forward, Z=Up)`.
    pub origin: [f32; 3],
    /// Linear velocity in units/sec.
    pub velocity: [f32; 3],
    /// Inherited conveyor/platform base velocity in units/sec.
    pub base_velocity: [f32; 3],
    /// View angles `[pitch, yaw, roll]` in degrees.
    pub angles: [f32; 3],
    /// Additive camera punch angles `[pitch, yaw, roll]` in degrees.
    pub punch_angle: [f32; 3],
    /// Explicit padding to complete 64-byte L1 cache line alignment.
    pub _pad: u32,
}

const _: () = assert!(core::mem::size_of::<KinematicsIr>() == 64);

/// Player/Entity hull bounding box specification.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct BoundsIr {
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
    pub solid: u8,
    pub hull_index: u8,
    pub _pad: [u8; 2],
}

impl Default for BoundsIr {
    fn default() -> Self {
        Self {
            mins: PLAYER_HULL_MIN_STANDING,
            maxs: PLAYER_HULL_MAX_STANDING,
            solid: 3, // SOLID_SLIDEBOX parity default
            hull_index: 0,
            _pad: [0; 2],
        }
    }
}

/// Canonical spatial raycast and hull trace output.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TraceResult {
    /// Fraction of the sweep completed before obstruction [0.0..1.0].
    pub fraction: f32,
    /// Absolute world position where the hull stopped or impacted.
    pub endpos: [f32; 3],
    /// Surface normal vector at point of impact (normalized).
    pub normal: [f32; 3],
    /// True if the trace started inside solid geometry.
    pub start_solid: bool,
    /// True if the hull was completely enclosed in solid geometry.
    pub all_solid: bool,
    /// Entity ID that was struck (0 = worldspawn, >0 = specific brush/studio entity).
    pub hit_entity: u32,
}

impl Default for TraceResult {
    fn default() -> Self {
        Self {
            fraction: 1.0,
            endpos: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            start_solid: false,
            all_solid: false,
            hit_entity: 0,
        }
    }
}

/// Ladder contact point and geometry orientation.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct LadderContact {
    /// Outward climbing normal vector perpendicular to the ladder face.
    pub normal: [f32; 3],
    /// Geometric center of the ladder entity bounding box in world space.
    pub center: [f32; 3],
    /// Entity ID of the ladder (`func_ladder`).
    pub entity_id: u32,
}

/// GoldSrc entity movement modes (`MOVETYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum MoveType {
    /// Standard player ground/air/water/ladder movement (`MOVETYPE_WALK`).
    #[default]
    Walk = 3,
    /// Gravity-free fly mode with world collisions (`MOVETYPE_FLY`).
    Fly = 5,
    /// Ballistic gravity + collision (`MOVETYPE_TOSS`).
    Toss = 6,
    /// Free-flight ignoring world geometry (`MOVETYPE_NOCLIP`).
    Noclip = 8,
    /// Spectator camera movement (`MOVETYPE_NONE` / spectator).
    Spectator = 12,
}

/// Input commands issued by a player during a physical tick (`usercmd_t`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct PlayerCmd {
    /// Desired forward/backward impulse (-maxspeed .. +maxspeed).
    pub forward_move: f32,
    /// Desired lateral strafe impulse (-maxspeed .. +maxspeed).
    pub side_move: f32,
    /// Desired vertical impulse.
    pub up_move: f32,
    /// Input button bitflags (`IN_JUMP`, `IN_DUCK`, `IN_SPEED`, etc.).
    pub buttons: u32,
    /// Player camera angles `[Pitch, Yaw, Roll]` in degrees.
    pub view_angles: [f32; 3],
    /// Command duration in milliseconds (`cmd.msec`, default 10 ms for 100 Hz).
    pub msec: u8,
    /// Impulse command byte (`cmd.impulse`).
    pub impulse: u8,
    /// Requested weapon slot selection (`cmd.weaponselect`).
    pub weapon_select: u8,
}

impl Default for PlayerCmd {
    fn default() -> Self {
        Self {
            forward_move: 0.0,
            side_move: 0.0,
            up_move: 0.0,
            buttons: 0,
            view_angles: [0.0; 3],
            msec: 10,
            impulse: 0,
            weapon_select: 0,
        }
    }
}

/// Full authoritative physical state of a GoldSrc player.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct PlayerState {
    /// World position of player center origin (waist).
    pub origin: [f32; 3],
    /// Current velocity vector (units per second).
    pub velocity: [f32; 3],
    /// World orientation angles `[Pitch, Yaw, Roll]` in degrees.
    pub angles: [f32; 3],
    /// Camera eye height offset along the Z axis relative to `origin`.
    pub view_height: f32,
    /// Active movement mode (`Walk`, `Noclip`, `Toss`, `Fly`, `Spectator`).
    pub move_type: MoveType,
    /// True if the player is resting on a walkable solid floor.
    pub on_ground: bool,
    /// Previous tick ground flag for step-sound / landing checks.
    pub old_onground: bool,
    /// True if the player's bounding box is compressed to ducking hull (`HULL_DUCKING`).
    pub is_ducking: bool,
    /// True if ducking transition is currently active (`bInDuck`).
    pub in_duck: bool,
    /// Remaining time for duck transition in milliseconds (`flDuckTime`).
    pub duck_time_ms: f32,
    /// Jump stamina penalty timer in milliseconds (`fuser2`).
    pub jump_penalty_ms: f32,
    /// Step sound cooldown timer in milliseconds.
    pub step_sound_time_ms: f32,
    /// Downward vertical velocity prior to landing (for falling damage / sound).
    pub fall_velocity: f32,
    /// Base velocity imparted by moving platforms/doors/conveyors (`basevelocity`).
    pub base_velocity: [f32; 3],
    /// Screen punch angle [Pitch, Yaw, Roll] from landing impact or recoil (`punchangle`).
    pub punch_angle: [f32; 3],
    /// Surface friction modifier (`pmove->friction`, default 1.0).
    pub surface_friction: f32,
    /// True if player is actively mounted on a ladder (`g_onladder`).
    pub on_ladder: bool,
    /// Water immersion level (`0` = dry, `1` = feet, `2` = waist, `3` = eyes).
    pub water_level: u8,
    /// BSP contents value at water sample point (`CONTENTS_WATER`, etc.).
    pub water_type: i32,
    /// Remaining water-jump timer in milliseconds.
    pub water_jump_time_ms: f32,
    /// Water-jump exit horizontal velocity.
    pub water_jump_vel: [f32; 3],
    /// Entity flags bitfield (`FL_ONGROUND`, `FL_DUCKING`, `FL_ONTRAIN`, etc.).
    pub flags: u32,
    /// Previous tick's button state for edge-detection (jump/duck triggers).
    pub old_buttons: u32,
    /// True if the player is dead and physics simulation should halt.
    pub dead: bool,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            origin: [0.0; 3],
            velocity: [0.0; 3],
            angles: [0.0; 3],
            view_height: VEC_VIEW_STANDING,
            move_type: MoveType::Walk,
            on_ground: false,
            old_onground: false,
            is_ducking: false,
            in_duck: false,
            duck_time_ms: 0.0,
            jump_penalty_ms: 0.0,
            step_sound_time_ms: 0.0,
            fall_velocity: 0.0,
            base_velocity: [0.0; 3],
            punch_angle: [0.0; 3],
            surface_friction: 1.0,
            on_ladder: false,
            water_level: 0,
            water_type: CONTENTS_EMPTY,
            water_jump_time_ms: 0.0,
            water_jump_vel: [0.0; 3],
            flags: 0,
            old_buttons: 0,
            dead: false,
        }
    }
}

impl PlayerState {
    /// Creates a fresh player state at the designated spawn origin and yaw angle.
    #[must_use]
    pub fn new_at_spawn(origin: [f32; 3], yaw: f32) -> Self {
        Self {
            origin,
            angles: [0.0, yaw, 0.0],
            view_height: VEC_VIEW_STANDING,
            on_ground: false,
            ..Default::default()
        }
    }

    /// Returns the active collision hull index (Hull 1 = Standing, Hull 3 = Ducking).
    #[inline]
    #[must_use]
    pub const fn active_hull(&self) -> u32 {
        if self.is_ducking {
            HULL_DUCKING
        } else {
            HULL_STANDING
        }
    }

    /// Computes total horizontal speed `sqrt(vx^2 + vy^2)`.
    #[cfg(feature = "std")]
    #[inline]
    #[must_use]
    pub fn horizontal_speed(&self) -> f32 {
        self.velocity[0].hypot(self.velocity[1])
    }
}

/// Movement cvars and environment properties (`movevars_t`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct MoveVars {
    /// World gravity acceleration (default 800.0 u/s²).
    pub gravity: f32,
    /// Entity-specific gravity scale (`entgravity`, default 1.0).
    pub entgravity: f32,
    /// Velocity threshold below which friction applies proportionally (default 75.0 u/s in CS 1.6).
    pub stopspeed: f32,
    /// Maximum player horizontal ground speed (default 250.0 u/s for knife/bare-hands in CS 1.6).
    pub maxspeed: f32,
    /// Ground acceleration factor (default 5.0 in CS 1.6, sv_accelerate 5.0).
    pub accelerate: f32,
    /// Air acceleration factor for strafes (default 10.0 in competitive CS 1.6).
    pub airaccelerate: f32,
    /// Water acceleration factor (`sv_wateraccelerate`, default 10.0).
    pub wateraccelerate: f32,
    /// Ground surface friction coefficient (default 4.0).
    pub friction: f32,
    /// Water friction coefficient (`sv_waterfriction`, default 1.0).
    pub waterfriction: f32,
    /// Edge friction factor (default 2.0, sv_edgefriction).
    pub edgefriction: f32,
    /// Maximum velocity bound before clamp (default 2000.0, sv_maxvelocity).
    pub maxvelocity: f32,
    /// Maximum vertical height the player can step up automatically (default 18.0 units).
    pub stepsize: f32,
    /// Speed multiplier while crouching (default 0.333).
    pub ducking_speed_multiplier: f32,
    /// Speed multiplier while walking (default 0.52).
    pub walking_speed_multiplier: f32,
    /// Velocity bounce coefficient (default 1.0 = full reflection).
    pub bounce: f32,
    /// Allow bunnyhopping without speed penalty (sv_enablebunnyhopping).
    pub enable_bunnyhopping: bool,
}

impl Default for MoveVars {
    fn default() -> Self {
        Self {
            gravity: 800.0,
            entgravity: 1.0,
            stopspeed: 75.0,
            maxspeed: 250.0,
            accelerate: 5.0,
            airaccelerate: 10.0,
            wateraccelerate: 10.0,
            friction: 4.0,
            waterfriction: 1.0,
            edgefriction: 2.0,
            maxvelocity: 2000.0,
            stepsize: 18.0,
            ducking_speed_multiplier: PLAYER_DUCKING_MULTIPLIER,
            walking_speed_multiplier: 0.52,
            bounce: 1.0,
            enable_bunnyhopping: false,
        }
    }
}

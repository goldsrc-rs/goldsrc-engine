//! Game rules lifecycle, command origin sandboxing, and hook verdicts.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Origin of a console command or cvar mutation for slowhack sandboxing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum CommandOrigin {
    /// Typed directly by the local user in the console or bound key.
    LocalUser = 0,
    /// Executed from a local `.cfg` file.
    ConfigExec = 1,
    /// Received from a remote server via `SVC_STUFFTEXT`.
    ServerStuffText = 2,
}

/// Entity interaction activation mode (`USE_TYPE` in GoldSrc).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum UseType {
    /// Deactivate / close / turn off.
    Off = 0,
    /// Activate / open / turn on.
    On = 1,
    /// Set explicit numeric state (`value`).
    Set = 2,
    /// Flip current state (default for player `+use`).
    Toggle = 3,
}

/// Hook verdict mirroring Metamod-R execution control without C globals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum HookVerdict<T> {
    /// Hook did not inspect or alter execution.
    Ignored,
    /// Hook reacted side-effectfully; continue normal execution.
    Handled,
    /// Execute original engine behavior, then replace return value with `T`.
    Override(T),
    /// Halt engine execution immediately and return `T`.
    Supercede(T),
}

/// Canonical command/event bus messages bridging ECS systems and legacy hooks.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum EngineCommandIr {
    /// Schedules or triggers an entity think pulse.
    ScheduleThink {
        entity_id: u32,
        next_think_secs: f64,
    },
    /// Notifies logic systems of a collision impact pair (never mutates during Phase 2).
    ContactImpact {
        entity_a: u32,
        entity_b: u32,
        impact_point: [f32; 3],
        normal: [f32; 3],
    },
    /// Requests state activation on a target entity.
    Interact {
        target_id: u32,
        activator_id: u32,
        caller_id: u32,
        use_type: UseType,
        value: f32,
    },
    /// Applies impulse or kinetic damage from logic phase to physics/health systems.
    Damage {
        target_id: u32,
        inflictor_id: u32,
        attacker_id: u32,
        amount: f32,
        damage_bits: u32,
    },
    /// Triggers a 3D spatial sound with GoldSrc attenuation coefficient.
    EmitSound {
        entity_id: u32,
        channel: u8,
        volume: f32,
        attenuation: f32,
        pitch: u8,
        origin: [f32; 3],
    },
}

/// Radar marker shape conforming to CS 1.6 Z-axis elevation convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum RadarGlyphKind {
    /// Target is on approximately the same elevation (`|ΔZ| < 128`).
    #[default]
    Dot = 0,
    /// Target is elevated above observer (`ΔZ <= -128` in GoldSrc player-minus-target).
    AboveT = 1,
    /// Target is below observer (`ΔZ >= 128`).
    BelowFlippedT = 2,
    /// Planted objective / urgent cross indicator (`X`).
    Cross = 3,
}

/// Normalized RGBA8 color for HUD/Radar primitives.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct RadarColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RadarColor {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Game-agnostic radar blip descriptor emitted by GameRules plugins.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct RadarMarkerIr {
    /// World coordinates in GoldSrc axes `(X=Right, Y=Forward, Z=Up)`.
    pub world_pos: [f32; 3],
    /// Visual color on the radar disc.
    pub color: RadarColor,
    /// Forced glyph override (if `Some(Cross)` e.g. planted C4), otherwise derived from `ΔZ`.
    pub force_glyph: Option<RadarGlyphKind>,
    /// Whether this marker is currently visible (handles blink phase).
    pub visible: bool,
}

/// Universal Game Rules lifecycle and policy SPI.
pub trait GameRules {
    /// Returns the human-readable identifier of the game rules (e.g. "Counter-Strike 1.6").
    fn game_name(&self) -> &'static str;

    /// Invoked at the start of a round to reset entity states and map objectives.
    fn on_round_start(&mut self);

    /// Invoked every tick during the simulation phase.
    fn update_round(&mut self, dt: f32);

    /// Determines whether friendly fire is currently permitted.
    fn is_friendly_fire_enabled(&self) -> bool {
        false
    }

    /// Determines whether a player is currently eligible to access the buy menu.
    fn can_player_buy(&self, player_id: u32) -> bool {
        let _ = player_id;
        false
    }
}

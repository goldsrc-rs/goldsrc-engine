//! Simulation clock and 5-phase deterministic frame lifecycle.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Canonical 5-phase deterministic frame execution order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum EnginePhase {
    /// Phase 1: Packet ingestion, `UserCmd` capture, legacy dirty outbound sync.
    Ingestion = 0,
    /// Phase 2: Deterministic FixedUpdate kinematics & collision contact gathering.
    Physics = 1,
    /// Phase 3: Pluggable GameRules, triggers, ballistics, and hook dispatch.
    Logic = 2,
    /// Phase 4: Structural mutations, entity spawn/despawn, snapshot commit.
    Mutation = 3,
    /// Phase 5: Interpolation, audio DSP mixing, particles, and HUD/Radar draw.
    Presentation = 4,
}

/// Abstract game tick and continuous time source.
pub trait Clock {
    /// Current continuous simulation time in seconds.
    fn now_secs(&self) -> f64;

    /// Fixed simulation delta time for the current tick in seconds.
    fn delta_secs(&self) -> f32;

    /// Monotonically increasing tick counter.
    fn current_tick(&self) -> u64;
}

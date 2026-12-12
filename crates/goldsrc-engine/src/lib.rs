//! # GoldSrc.rs Engine Facade
//!
//! Top-level vendor-agnostic GoldSrc engine facade composing:
//! - [`goldsrc_formats_ir`] — Canonical zero-copy IR & physics structures
//! - [`goldsrc_engine_api`] — Pure `#![no_std]` SPI traits & 3-Tier builders
//! - [`goldsrc_engine_core`] — 5-phase SMA pipeline, Cvar sandbox, command router, lock-free queue
//! - [`goldsrc_engine_physics`] — ReGameDLL `pm_shared` deterministic physics & BSP hull collision
//! - [`goldsrc_engine_ffi`] — `abi-barrier` C-ABI boundary & 2048-slot `GhostEdictTable`
//! - [`goldsrc_formats`], [`goldsrc_vfs`], [`goldsrc_engine_audio`], [`goldsrc_engine_net`]

pub use goldsrc_engine_api as api;
pub use goldsrc_engine_audio as audio;
pub use goldsrc_engine_core as core;
pub use goldsrc_engine_ffi as ffi;
pub use goldsrc_engine_net as net;
pub use goldsrc_engine_physics as physics;
pub use goldsrc_formats as formats;
pub use goldsrc_formats_ir as ir;
pub use goldsrc_vfs as vfs;

use goldsrc_engine_core::{
    CommandRouter, CorePipelineError, CvarRegistry, EngineFrameContext, FrameIntent, FrameOutcome,
    build_frame_pipeline,
};
use goldsrc_engine_ffi::GhostEdictTable;

/// Headless GoldSrc.rs engine runtime instance.
pub struct GoldSrcEngine {
    pub context: EngineFrameContext,
    pub cvars: CvarRegistry,
    pub commands: CommandRouter,
    pub edicts: GhostEdictTable,
    tick_counter: u64,
}

impl Default for GoldSrcEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl GoldSrcEngine {
    /// Creates a new headless [`GoldSrcEngine`] with initialized cvar sandbox, command router, and edict table.
    #[must_use]
    pub fn new() -> Self {
        Self {
            context: EngineFrameContext::default(),
            cvars: CvarRegistry::new(),
            commands: CommandRouter::new(),
            edicts: GhostEdictTable::new(),
            tick_counter: 0,
        }
    }

    /// Executes a single deterministic 5-phase SMA engine tick.
    pub fn step_frame(&mut self, dt: f32) -> Result<FrameOutcome, CorePipelineError> {
        self.tick_counter = self.tick_counter.saturating_add(1);
        let mut pipeline = build_frame_pipeline();
        pipeline.dispatch(
            &mut self.context,
            FrameIntent {
                target_tick: self.tick_counter,
                dt,
            },
        )
    }

    /// Returns the current monotonic simulation tick.
    #[must_use]
    pub const fn current_tick(&self) -> u64 {
        self.tick_counter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_facade_steps_5_phase_tick() {
        let mut engine = GoldSrcEngine::new();
        let outcome = engine.step_frame(0.01).unwrap();
        assert_eq!(outcome.tick, 1);
        assert_eq!(outcome.completed_phases_mask, 0b1_1111);
        assert_eq!(engine.current_tick(), 1);
    }
}

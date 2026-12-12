//! 5-phase monomorphic SMA frame pipeline via `stitch-core`.

use crate::clock::EngineClock;
use goldsrc_engine_api::EnginePhase;
use goldsrc_formats_ir::KinematicsIr;
use stitch_core::{Blackboard, FlowControl, Layer, Pipeline, StackNode, Terminal, TerminalNode};
use thiserror::Error;

/// Errors emitted during the 5-phase frame pipeline execution.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CorePipelineError {
    #[error("pipeline halted at phase {0:?}: {1}")]
    Halted(EnginePhase, &'static str),
}

/// 64-byte cache-aligned frame blackboard shared across all 5 SMA phases.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy)]
pub struct EngineFrameContext {
    pub tick: u64,
    pub dt: f32,
    pub completed_phases_mask: u8,
    pub commands_processed: u32,
    pub clock: EngineClock,
    pub kinematics: KinematicsIr,
}

impl Default for EngineFrameContext {
    fn default() -> Self {
        Self {
            tick: 0,
            dt: 1.0 / 100.0,
            completed_phases_mask: 0,
            commands_processed: 0,
            clock: EngineClock::default(),
            kinematics: KinematicsIr::default(),
        }
    }
}

impl Blackboard for EngineFrameContext {}

/// Frame execution intent entering Phase 1 (`Ingestion`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameIntent {
    pub target_tick: u64,
    pub dt: f32,
}

/// Frame execution outcome returned after Phase 5 (`Presentation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameOutcome {
    pub tick: u64,
    pub completed_phases_mask: u8,
}

/// Phase 1: Packet ingestion and `UserCmd` capture.
#[derive(Debug, Default, Clone, Copy)]
pub struct IngestionLayer;

impl Layer<EngineFrameContext, FrameIntent, FrameOutcome, CorePipelineError> for IngestionLayer {
    #[inline(always)]
    fn on_enter(
        &self,
        ctx: &mut EngineFrameContext,
        intent: FrameIntent,
    ) -> FlowControl<FrameIntent, FrameOutcome, CorePipelineError> {
        if !intent.dt.is_finite() || intent.dt <= 0.0 {
            return FlowControl::Halt(CorePipelineError::Halted(
                EnginePhase::Ingestion,
                "invalid non-positive or non-finite dt",
            ));
        }
        ctx.tick = intent.target_tick;
        ctx.dt = intent.dt;
        ctx.clock.advance_to(intent.target_tick, intent.dt);
        ctx.completed_phases_mask = 1 << (EnginePhase::Ingestion as u8);
        FlowControl::Proceed(intent)
    }

    #[inline(always)]
    fn on_exit(
        &self,
        _ctx: &mut EngineFrameContext,
        _outcome: &mut Result<FrameOutcome, CorePipelineError>,
    ) {
    }
}

/// Phase 2: Deterministic physics kinematics and collision contact gathering.
#[derive(Debug, Default, Clone, Copy)]
pub struct PhysicsLayer;

impl Layer<EngineFrameContext, FrameIntent, FrameOutcome, CorePipelineError> for PhysicsLayer {
    #[inline(always)]
    fn on_enter(
        &self,
        ctx: &mut EngineFrameContext,
        intent: FrameIntent,
    ) -> FlowControl<FrameIntent, FrameOutcome, CorePipelineError> {
        ctx.completed_phases_mask |= 1 << (EnginePhase::Physics as u8);
        FlowControl::Proceed(intent)
    }

    #[inline(always)]
    fn on_exit(
        &self,
        _ctx: &mut EngineFrameContext,
        _outcome: &mut Result<FrameOutcome, CorePipelineError>,
    ) {
    }
}

/// Phase 3: GameRules, triggers, ballistics, and hook dispatch.
#[derive(Debug, Default, Clone, Copy)]
pub struct LogicLayer;

impl Layer<EngineFrameContext, FrameIntent, FrameOutcome, CorePipelineError> for LogicLayer {
    #[inline(always)]
    fn on_enter(
        &self,
        ctx: &mut EngineFrameContext,
        intent: FrameIntent,
    ) -> FlowControl<FrameIntent, FrameOutcome, CorePipelineError> {
        ctx.completed_phases_mask |= 1 << (EnginePhase::Logic as u8);
        FlowControl::Proceed(intent)
    }

    #[inline(always)]
    fn on_exit(
        &self,
        _ctx: &mut EngineFrameContext,
        _outcome: &mut Result<FrameOutcome, CorePipelineError>,
    ) {
    }
}

/// Phase 4: Structural mutations, entity spawn/despawn, snapshot commit.
#[derive(Debug, Default, Clone, Copy)]
pub struct MutationLayer;

impl Layer<EngineFrameContext, FrameIntent, FrameOutcome, CorePipelineError> for MutationLayer {
    #[inline(always)]
    fn on_enter(
        &self,
        ctx: &mut EngineFrameContext,
        intent: FrameIntent,
    ) -> FlowControl<FrameIntent, FrameOutcome, CorePipelineError> {
        ctx.completed_phases_mask |= 1 << (EnginePhase::Mutation as u8);
        FlowControl::Proceed(intent)
    }

    #[inline(always)]
    fn on_exit(
        &self,
        _ctx: &mut EngineFrameContext,
        _outcome: &mut Result<FrameOutcome, CorePipelineError>,
    ) {
    }
}

/// Phase 5 (Terminal): Interpolation, audio DSP mixing, and HUD/presentation commit.
#[derive(Debug, Default, Clone, Copy)]
pub struct PresentationTerminal;

impl Terminal<EngineFrameContext, FrameIntent, FrameOutcome, CorePipelineError>
    for PresentationTerminal
{
    #[inline(always)]
    fn execute(
        &mut self,
        ctx: &mut EngineFrameContext,
        _intent: FrameIntent,
    ) -> Result<FrameOutcome, CorePipelineError> {
        ctx.completed_phases_mask |= 1 << (EnginePhase::Presentation as u8);
        Ok(FrameOutcome {
            tick: ctx.tick,
            completed_phases_mask: ctx.completed_phases_mask,
        })
    }
}

/// Type alias for the monomorphic 5-phase SMA frame pipeline.
pub type FramePipeline = Pipeline<
    EngineFrameContext,
    FrameIntent,
    FrameOutcome,
    CorePipelineError,
    StackNode<
        IngestionLayer,
        StackNode<
            PhysicsLayer,
            StackNode<LogicLayer, StackNode<MutationLayer, TerminalNode<PresentationTerminal>>>,
        >,
    >,
>;

/// Builds the zero-cost monomorphic 5-phase SMA frame pipeline.
#[must_use]
pub fn build_frame_pipeline() -> FramePipeline {
    Pipeline::on_terminal(PresentationTerminal)
        .wrap(MutationLayer)
        .wrap(LogicLayer)
        .wrap(PhysicsLayer)
        .wrap(IngestionLayer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_5_phase_sma_pipeline() {
        let mut pipeline = build_frame_pipeline();
        let mut ctx = EngineFrameContext::default();
        let outcome = pipeline
            .dispatch(
                &mut ctx,
                FrameIntent {
                    target_tick: 42,
                    dt: 0.01,
                },
            )
            .expect("pipeline must succeed");

        assert_eq!(outcome.tick, 42);
        assert_eq!(outcome.completed_phases_mask, 0b1_1111);
    }

    #[test]
    fn test_pipeline_rejects_invalid_dt() {
        let mut pipeline = build_frame_pipeline();
        let mut ctx = EngineFrameContext::default();
        let err = pipeline
            .dispatch(
                &mut ctx,
                FrameIntent {
                    target_tick: 1,
                    dt: f32::NAN,
                },
            )
            .unwrap_err();
        assert!(matches!(
            err,
            CorePipelineError::Halted(EnginePhase::Ingestion, _)
        ));
    }
}

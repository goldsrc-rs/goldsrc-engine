//! # GoldSrc Engine Core
//!
//! Core runtime infrastructure built on the Sewing Machine Architecture (SMA):
//! - 5-phase monomorphic frame pipeline (`stitch-core`)
//! - Dual-layer Cvar sandbox (`statefs-core`) rejecting `ServerStuffText` slowhacks
//! - Hierarchical command router (`modtree-core`)
//! - Lock-free SPSC command queue (`wire-ring`)
//! - Zero-allocation tick rollback `SnapshotBuffer`
//! - Process self-defense guard helper (`proc-safety`)

pub mod clock;
pub mod commands;
pub mod cvar;
pub mod pipeline;
pub mod queue;
pub mod safety;
pub mod snapshot;

pub use clock::EngineClock;
pub use commands::{CommandError, CommandRouter};
pub use cvar::{CvarError, CvarFlags, CvarRegistry, clean_path_cow};
pub use pipeline::{
    CorePipelineError, EngineFrameContext, FrameIntent, FrameOutcome, IngestionLayer, LogicLayer,
    MutationLayer, PhysicsLayer, PresentationTerminal, build_frame_pipeline,
};
pub use queue::{CommandConsumer, CommandProducer, create_command_queue};
pub use safety::{SafetyGuardError, init_process_safety};
pub use snapshot::SnapshotBuffer;

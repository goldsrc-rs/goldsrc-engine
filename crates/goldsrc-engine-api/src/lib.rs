//! # GoldSrc Engine API
//!
//! Pure, vendor-agnostic engine abstractions and lifecycle SPI contracts.
//! Zero engine dependencies, zero game-specific logic, and `#![no_std]` compatible.

#![cfg_attr(not(feature = "std"), no_std)]

pub mod assets;
pub mod audio;
#[cfg(feature = "builder")]
pub mod builder;
pub mod net;
pub mod physics;
pub mod rules;
pub mod spatial;
pub mod time;
pub mod ui;

pub use goldsrc_formats_ir as ir;
pub use goldsrc_formats_ir::*;

pub use assets::AssetSource;
pub use audio::AudioSink;
pub use net::{NetworkThreatFilter, ServerTransport, ThreatVerdict, TransportError};
pub use physics::MovementKernel;
pub use rules::{
    CommandOrigin, EngineCommandIr, GameRules, HookVerdict, RadarColor, RadarGlyphKind,
    RadarMarkerIr, UseType,
};
pub use spatial::WorldTrace;
pub use time::{Clock, EnginePhase};
pub use ui::UiBackend;

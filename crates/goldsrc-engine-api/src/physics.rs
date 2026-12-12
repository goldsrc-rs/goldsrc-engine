//! Deterministic movement kernel SPI contract.

use crate::spatial::WorldTrace;
use goldsrc_formats_ir::{MoveVars, PlayerCmd, PlayerState};

/// Abstract deterministic player movement kernel over [`WorldTrace`].
pub trait MovementKernel {
    /// Advances `state` by `dt` seconds using `cmd`, `vars`, and `world`.
    fn step_player(
        &self,
        state: &mut PlayerState,
        cmd: &PlayerCmd,
        vars: &MoveVars,
        world: &dyn WorldTrace,
        dt: f32,
    );
}

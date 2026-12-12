//! Finite State Machine transitions for player movement regimes via `machine-core`.

use goldsrc_engine_api::physics::MovementKernel;
use goldsrc_engine_api::spatial::WorldTrace;
use goldsrc_formats_ir::{MoveType, MoveVars, PlayerCmd, PlayerState};
use machine_core::{Machine, Step};

use crate::movement::pm_player_move;

/// Canonical player movement regime state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum MovementRegime {
    #[default]
    Ground = 0,
    Air = 1,
    Ladder = 2,
    Water = 3,
    Noclip = 4,
}

impl MovementRegime {
    /// Classifies the current [`PlayerState`] into its canonical movement regime.
    #[must_use]
    pub const fn from_player_state(state: &PlayerState) -> Self {
        match state.move_type {
            MoveType::Noclip | MoveType::Spectator => Self::Noclip,
            _ if state.on_ladder => Self::Ladder,
            _ if state.water_level > 1 => Self::Water,
            _ if state.on_ground => Self::Ground,
            _ => Self::Air,
        }
    }
}

/// Transition step inputs for [`MovementFsm`].
pub struct MovementStepInput<'a, W: WorldTrace + ?Sized> {
    pub cmd: &'a PlayerCmd,
    pub vars: &'a MoveVars,
    pub world: &'a W,
    pub dt: f32,
}

impl<W: WorldTrace + ?Sized> Clone for MovementStepInput<'_, W> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<W: WorldTrace + ?Sized> Copy for MovementStepInput<'_, W> {}

/// Deterministic `machine-core` FSM governing player movement regime transitions.
#[derive(Debug, Clone)]
pub struct MovementFsm<'a, W: WorldTrace + ?Sized> {
    pub state: PlayerState,
    pub regime: MovementRegime,
    _marker: core::marker::PhantomData<&'a W>,
}

impl<W: WorldTrace + ?Sized> Default for MovementFsm<'_, W> {
    fn default() -> Self {
        Self::new(PlayerState::default())
    }
}

impl<W: WorldTrace + ?Sized> MovementFsm<'_, W> {
    /// Creates a new FSM initialized at `state`.
    #[must_use]
    pub fn new(state: PlayerState) -> Self {
        let regime = MovementRegime::from_player_state(&state);
        Self {
            state,
            regime,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<'a, W: WorldTrace + ?Sized> Machine for MovementFsm<'a, W> {
    type Yield = MovementRegime;
    type Resume = MovementStepInput<'a, W>;
    type Return = ();

    fn step(&mut self, resume: Self::Resume) -> Step<Self::Yield, Self::Return> {
        if self.state.dead {
            return Step::Done(());
        }
        pm_player_move(
            &mut self.state,
            resume.cmd,
            resume.vars,
            resume.dt,
            resume.world,
        );
        self.regime = MovementRegime::from_player_state(&self.state);
        Step::Yielded(self.regime)
    }
}

/// Concrete [`MovementKernel`] implementation backed by `pm_player_move`.
#[derive(Debug, Default, Clone, Copy)]
pub struct GoldSrcMovementKernel;

impl MovementKernel for GoldSrcMovementKernel {
    fn step_player<W: WorldTrace + ?Sized>(
        &self,
        state: &mut PlayerState,
        cmd: &PlayerCmd,
        vars: &MoveVars,
        world: &W,
        dt: f32,
    ) {
        pm_player_move(state, cmd, vars, dt, world);
    }
}

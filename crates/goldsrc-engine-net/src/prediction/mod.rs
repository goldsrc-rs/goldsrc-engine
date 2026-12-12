//! Sub-tick input capture, deterministic rollback, and decoupled visual smoothing.

pub mod cmd;
pub mod rollback;
pub mod smoothing;

pub use cmd::{
    IN_ATTACK, IN_ATTACK2, IN_BACK, IN_CANCEL, IN_DUCK, IN_FORWARD, IN_JUMP, IN_LEFT, IN_MOVELEFT,
    IN_MOVERIGHT, IN_RELOAD, IN_RIGHT, IN_SPEED, IN_USE, UNACKED_RING_SIZE, UnackedCmdRing,
    UserCmd,
};
pub use goldsrc_formats_ir::{FL_DUCKING, FL_ONGROUND, MoveVars, PlayerCmd, PlayerState};
pub use rollback::{PredictionEngine, RollbackEngine, RollbackReconciler};
pub use smoothing::VisualSmoother;

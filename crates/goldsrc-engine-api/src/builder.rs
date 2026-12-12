//! Additive 3-Tier fluent builders for `goldsrc-engine-api` (`feature = "builder"`).

use goldsrc_formats_ir::{MoveVars, PlayerCmd};

/// Fluent builder for [`PlayerCmd`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerCmdBuilder {
    cmd: PlayerCmd,
}

impl PlayerCmdBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            cmd: PlayerCmd::default(),
        }
    }

    #[must_use]
    pub const fn forward_move(mut self, val: f32) -> Self {
        self.cmd.forward_move = val;
        self
    }

    #[must_use]
    pub const fn side_move(mut self, val: f32) -> Self {
        self.cmd.side_move = val;
        self
    }

    #[must_use]
    pub const fn up_move(mut self, val: f32) -> Self {
        self.cmd.up_move = val;
        self
    }

    #[must_use]
    pub const fn buttons(mut self, buttons: u32) -> Self {
        self.cmd.buttons = buttons;
        self
    }

    #[must_use]
    pub const fn view_angles(mut self, angles: [f32; 3]) -> Self {
        self.cmd.view_angles = angles;
        self
    }

    #[must_use]
    pub const fn msec(mut self, msec: u8) -> Self {
        self.cmd.msec = msec;
        self
    }

    #[must_use]
    pub const fn build(self) -> PlayerCmd {
        self.cmd
    }
}

/// Fluent builder for [`MoveVars`].
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveVarsBuilder {
    vars: MoveVars,
}

impl MoveVarsBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            vars: MoveVars::default(),
        }
    }

    #[must_use]
    pub const fn gravity(mut self, gravity: f32) -> Self {
        self.vars.gravity = gravity;
        self
    }

    #[must_use]
    pub const fn maxspeed(mut self, maxspeed: f32) -> Self {
        self.vars.maxspeed = maxspeed;
        self
    }

    #[must_use]
    pub const fn accelerate(mut self, accelerate: f32) -> Self {
        self.vars.accelerate = accelerate;
        self
    }

    #[must_use]
    pub const fn airaccelerate(mut self, airaccelerate: f32) -> Self {
        self.vars.airaccelerate = airaccelerate;
        self
    }

    #[must_use]
    pub const fn enable_bunnyhopping(mut self, enable: bool) -> Self {
        self.vars.enable_bunnyhopping = enable;
        self
    }

    #[must_use]
    pub const fn build(self) -> MoveVars {
        self.vars
    }
}

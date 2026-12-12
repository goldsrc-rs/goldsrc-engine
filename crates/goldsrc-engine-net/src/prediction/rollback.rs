//! Deterministic rollback, replay engine, and misprediction reconciliation
//! wired directly to `goldsrc_formats_ir` and `goldsrc_engine_physics::pm_player_move`.

use goldsrc_engine_physics::{WorldTrace, pm_player_move};
use goldsrc_formats_ir::{MoveVars, PlayerState};

use super::cmd::{UNACKED_RING_SIZE, UnackedCmdRing, UserCmd};
use super::smoothing::VisualSmoother;

/// Tolerance threshold (in GoldSrc units / inches squared) before triggering a rollback replay.
const MISPREDICTION_THRESHOLD_SQ: f32 = 0.01;

/// Deterministic client-side prediction and rollback reconciler backed by `pm_player_move`.
pub struct RollbackReconciler {
    current_predicted: PlayerState,
    history_states: [PlayerState; UNACKED_RING_SIZE],
    unacked_cmds: UnackedCmdRing,
    smoother: VisualSmoother,
    fixed_dt: f32,
    last_predicted_cmd: u32,
}

/// Alias for [`RollbackReconciler`] for backward compatibility.
pub type RollbackEngine = RollbackReconciler;

/// Alias for [`RollbackReconciler`] as the client-side prediction engine.
pub type PredictionEngine = RollbackReconciler;

impl RollbackReconciler {
    /// Creates a new rollback reconciler with the specified fixed simulation delta time (e.g., `1.0 / 128.0` or `1.0 / 100.0`).
    #[must_use]
    pub fn new(fixed_dt: f32) -> Self {
        Self {
            current_predicted: PlayerState::default(),
            history_states: [PlayerState::default(); UNACKED_RING_SIZE],
            unacked_cmds: UnackedCmdRing::new(),
            smoother: VisualSmoother::new(),
            fixed_dt,
            last_predicted_cmd: 0,
        }
    }

    /// Sets the initial authoritative player state (e.g. on spawn or map load).
    pub fn reset_state(&mut self, state: PlayerState) {
        self.current_predicted = state;
        self.history_states = [state; UNACKED_RING_SIZE];
        self.unacked_cmds = UnackedCmdRing::new();
        self.last_predicted_cmd = 0;
    }

    /// Predicts a new user input command locally using `pm_player_move` over `world`.
    pub fn predict_user_cmd(
        &mut self,
        cmd: UserCmd,
        vars: &MoveVars,
        world: &impl WorldTrace,
    ) -> PlayerState {
        self.unacked_cmds.push_cmd(cmd);
        let player_cmd = cmd.to_player_cmd();
        let dt = if cmd.msec > 0 {
            f32::from(cmd.msec) * 0.001
        } else {
            self.fixed_dt
        };
        pm_player_move(&mut self.current_predicted, &player_cmd, vars, dt, world);

        let slot = (cmd.command_number as usize) & (UNACKED_RING_SIZE - 1);
        self.history_states[slot] = self.current_predicted;
        self.last_predicted_cmd = cmd.command_number;

        self.current_predicted
    }

    /// Reconciles local predicted state with an authoritative server state update.
    ///
    /// If drift is detected, triggers zero-allocation deterministic rollback & replay
    /// through `pm_player_move` while feeding the visual smoother to eliminate snapping.
    pub fn on_server_update(
        &mut self,
        auth_state: PlayerState,
        acked_cmd_num: u32,
        vars: &MoveVars,
        world: &impl WorldTrace,
    ) {
        self.unacked_cmds.acknowledge(acked_cmd_num);

        let slot = (acked_cmd_num as usize) & (UNACKED_RING_SIZE - 1);
        let predicted_at_tick = self.history_states[slot];

        let drift = [
            predicted_at_tick.origin[0] - auth_state.origin[0],
            predicted_at_tick.origin[1] - auth_state.origin[1],
            predicted_at_tick.origin[2] - auth_state.origin[2],
        ];

        let drift_sq = drift[0] * drift[0] + drift[1] * drift[1] + drift[2] * drift[2];

        if drift_sq > MISPREDICTION_THRESHOLD_SQ {
            self.smoother.add_prediction_drift(drift);

            let mut state = auth_state;
            let remaining_cmds = self
                .unacked_cmds
                .get_unacked_range(acked_cmd_num.wrapping_add(1));

            for cmd in remaining_cmds {
                let player_cmd = cmd.to_player_cmd();
                let dt = if cmd.msec > 0 {
                    f32::from(cmd.msec) * 0.001
                } else {
                    self.fixed_dt
                };
                pm_player_move(&mut state, &player_cmd, vars, dt, world);
                let replay_slot = (cmd.command_number as usize) & (UNACKED_RING_SIZE - 1);
                self.history_states[replay_slot] = state;
            }

            self.current_predicted = state;
        }
    }

    /// Advances frame-rate dependent visual smoothing.
    pub fn update_render_smoothing(&mut self, render_dt: f32) {
        self.smoother.update(render_dt);
    }

    /// Computes the final visual render origin (with decoupled smoothing applied).
    #[inline(always)]
    #[must_use]
    pub fn visual_render_origin(&self) -> [f32; 3] {
        self.smoother
            .compute_render_origin(self.current_predicted.origin)
    }

    /// Returns the raw authoritative/predicted physical state.
    #[inline(always)]
    #[must_use]
    pub const fn physical_state(&self) -> &PlayerState {
        &self.current_predicted
    }

    /// Returns the sequence number of the last predicted command.
    #[inline(always)]
    #[must_use]
    pub const fn last_predicted_cmd(&self) -> u32 {
        self.last_predicted_cmd
    }

    /// Accesses the underlying visual smoother.
    #[inline(always)]
    #[must_use]
    pub const fn smoother(&self) -> &VisualSmoother {
        &self.smoother
    }
}

//! Unit tests for movement submodule primitives.

use super::*;
use goldsrc_formats_ir::{MoveVars, PlayerCmd, PlayerState};

#[test]
fn test_angle_vectors_cardinal() {
    let (fwd, right, up) = angle_vectors([0.0, 0.0, 0.0]);
    assert!((fwd[0] - 1.0).abs() < 1e-5);
    assert!(fwd[1].abs() < 1e-5);
    assert!(fwd[2].abs() < 1e-5);

    assert!(right[0].abs() < 1e-5);
    assert!((right[1] + 1.0).abs() < 1e-5);
    assert!(right[2].abs() < 1e-5);

    assert!(up[0].abs() < 1e-5);
    assert!(up[1].abs() < 1e-5);
    assert!((up[2] - 1.0).abs() < 1e-5);
}

#[test]
fn test_pm_check_velocity_clamps_and_sanitizes() {
    let mut vel = [f32::NAN, 5000.0, -5000.0];
    let mut origin = [f32::INFINITY, 10.0, -10.0];
    pm_check_velocity(&mut vel, &mut origin, 2000.0);
    assert_eq!(vel, [0.0, 2000.0, -2000.0]);
    assert_eq!(origin, [0.0, 10.0, -10.0]);
}

#[test]
fn test_pm_clip_velocity_wall_and_floor() {
    let (out, blocked) = pm_clip_velocity([100.0, 50.0, -100.0], [0.0, 0.0, 1.0], 1.0);
    assert_eq!(blocked & 0x01, 0x01);
    assert!((out[0] - 100.0).abs() < 1e-5);
    assert!((out[1] - 50.0).abs() < 1e-5);
    assert!(out[2].abs() < 1e-5);
}

#[test]
fn test_pm_spline_fraction_endpoints() {
    assert!((pm_spline_fraction(0.0, 2.5) - 0.0).abs() < 1e-6);
    assert!((pm_spline_fraction(0.4, 2.5) - 1.0).abs() < 1e-6);
    assert!((pm_spline_fraction(0.2, 2.5) - 0.5).abs() < 1e-6);
}

#[test]
fn test_pm_noclip_move_clamps_maxspeed() {
    let mut state = PlayerState::default();
    let vars = MoveVars::default();
    let cmd = PlayerCmd {
        forward_move: 1000.0,
        ..PlayerCmd::default()
    };
    pm_noclip_move(
        &mut state,
        &cmd,
        &vars,
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        0.5,
    );
    assert!((state.velocity[0] - vars.maxspeed).abs() < 1e-4);
    assert!((state.origin[0] - vars.maxspeed * 0.5).abs() < 1e-4);
}

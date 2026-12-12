//! Unit tests for StudioModel (`.mdl`) header validation and bone matrix math.

use super::bones_seq::{compute_bone_matrix, multiply_4x4};
use super::*;
use crate::ir::SkeletalRig;

#[test]
fn test_mdl_magic_and_version_validation() {
    let decoder = StudioMdlDecoder;

    // Truncated buffer
    let small_buf = [0u8; 100];
    let err = AssetDecoder::<SkeletalRig>::decode(&decoder, &small_buf).unwrap_err();
    match err {
        FormatError::BufferTooSmall { expected, got } => {
            assert_eq!(expected, core::mem::size_of::<MdlHeader>());
            assert_eq!(got, 100);
        }
        other => panic!("expected BufferTooSmall, got: {other:?}"),
    }

    // Invalid magic
    let mut invalid_magic_buf = vec![0u8; 244];
    invalid_magic_buf[0..4].copy_from_slice(b"BADM");
    let err = AssetDecoder::<SkeletalRig>::decode(&decoder, &invalid_magic_buf).unwrap_err();
    match err {
        FormatError::InvalidMagic { expected, got } => {
            assert_eq!(expected, MDL_MAGIC);
            assert_eq!(got, b"BADM");
        }
        other => panic!("expected InvalidMagic, got: {other:?}"),
    }

    // Unsupported version
    let mut bad_version_buf = vec![0u8; 244];
    bad_version_buf[0..4].copy_from_slice(b"IDST");
    bad_version_buf[4..8].copy_from_slice(&11u32.to_le_bytes());
    let err = AssetDecoder::<SkeletalRig>::decode(&decoder, &bad_version_buf).unwrap_err();
    match err {
        FormatError::UnsupportedVersion { expected, got } => {
            assert_eq!(expected, MDL_VERSION);
            assert_eq!(got, 11);
        }
        other => panic!("expected UnsupportedVersion, got: {other:?}"),
    }
}

#[test]
fn test_quaternion_and_matrix_math() {
    // Identity Euler angles (0, 0, 0)
    let angles = [0.0, 0.0, 0.0];
    let pos = [10.0, 20.0, 30.0];
    let mat = compute_bone_matrix(pos, angles);

    // Column 0
    assert!((mat[0] - 1.0).abs() < 1e-5);
    assert!(mat[1].abs() < 1e-5);
    assert!(mat[2].abs() < 1e-5);
    // Column 3 (translation)
    assert!((mat[12] - 10.0).abs() < 1e-5);
    assert!((mat[13] - 20.0).abs() < 1e-5);
    assert!((mat[14] - 30.0).abs() < 1e-5);
    assert!((mat[15] - 1.0).abs() < 1e-5);

    // Concatenate transforms
    let parent = compute_bone_matrix([5.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    let child = compute_bone_matrix([2.0, 3.0, 0.0], [0.0, 0.0, 0.0]);
    let combined = multiply_4x4(&parent, &child);
    assert!((combined[12] - 7.0).abs() < 1e-5);
    assert!((combined[13] - 3.0).abs() < 1e-5);
}

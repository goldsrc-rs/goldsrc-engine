//! Compact bit-packed integer and relative-pointer helpers (`odd-int` & `narrow-ptr`).

pub use narrow_ptr::RelPtr;
pub use odd_int::{OutOfRangeError, U6, U14};

/// Canonical 6-bit unsigned integer alias (0..=63, e.g. lightstyle indices, team/slot IDs).
#[allow(non_camel_case_types)]
pub type u6 = U6;

/// Canonical 14-bit unsigned integer alias (0..=16383, e.g. entity/model/sound table indices).
#[allow(non_camel_case_types)]
pub type u14 = U14;

/// Packs a `u8` into a 6-bit unsigned integer (`0..=63`).
#[inline]
pub fn pack_u6(value: u8) -> Result<u6, OutOfRangeError> {
    U6::from_u64(u64::from(value))
}

/// Packs a `u16` into a 14-bit unsigned integer (`0..=16383`).
#[inline]
pub fn pack_u14(value: u16) -> Result<u14, OutOfRangeError> {
    U14::from_u64(u64::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn test_odd_int_and_relptr_sizes() {
        assert_eq!(size_of::<u6>(), 1);
        assert_eq!(size_of::<u14>(), 2);
        assert_eq!(size_of::<RelPtr<u32, i32>>(), 4);
        assert_eq!(pack_u6(63).unwrap().to_u64(), 63);
        assert!(pack_u6(64).is_err());
        assert_eq!(pack_u14(16383).unwrap().to_u64(), 16383);
        assert!(pack_u14(16384).is_err());
    }
}

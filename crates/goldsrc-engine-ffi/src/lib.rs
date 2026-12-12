//! # GoldSrc Engine FFI
//!
//! Unbreakable C-ABI safe boundary powered by `abi-barrier`, providing
//! [`EdictHandle`], [`RawTakeDamageContext`], and the 2048-slot [`GhostEdictTable`]
//! with a 2048-bit (`[u64; 32]`) dirty-bitmask for O(popcount) legacy mod sync.

use abi_barrier::{PanicStrategy, catch_panic_barrier, ensure_non_null};
use goldsrc_engine_api::EngineCommandIr;
use goldsrc_formats_ir::{BoundsIr, KinematicsIr};
use narrow_ptr::RelPtr;
use odd_int::{U6, U14};
use stitch_data_layout::CacheAligned;
use thiserror::Error;

/// Maximum number of edicts supported in GoldSrc (2048 slots).
pub const MAX_EDICTS: usize = 2048;
/// Number of `u64` words in the 2048-bit dirty bitmask.
pub const DIRTY_WORDS: usize = MAX_EDICTS / 64;

/// Errors returned by FFI boundary validation.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum FfiError {
    #[error("edict handle index {0} is out of bounds (max {MAX_EDICTS})")]
    InvalidEdictIndex(u16),
    #[error("null pointer passed across C-ABI boundary")]
    NullPointer,
}

/// Validated handle to a legacy edict slot (`0..2048`).
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EdictHandle(pub u16);

impl EdictHandle {
    /// Creates an [`EdictHandle`] if `index < MAX_EDICTS`.
    #[inline]
    #[must_use]
    pub const fn new(index: u16) -> Option<Self> {
        if (index as usize) < MAX_EDICTS {
            Some(Self(index))
        } else {
            None
        }
    }

    /// Returns the raw slot index (`0..2048`).
    #[inline]
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// C-ABI `TakeDamage` context passed across the Metamod/ReGameDLL FFI boundary.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawTakeDamageContext {
    pub target: EdictHandle,
    pub inflictor: EdictHandle,
    pub attacker: EdictHandle,
    pub _pad: u16,
    pub damage: f32,
    pub damage_bits: u32,
}

impl RawTakeDamageContext {
    /// Converts this FFI context into a canonical [`EngineCommandIr::Damage`] message.
    #[must_use]
    pub const fn to_command_ir(self) -> EngineCommandIr {
        EngineCommandIr::Damage {
            target_id: self.target.0 as u32,
            inflictor_id: self.inflictor.0 as u32,
            attacker_id: self.attacker.0 as u32,
            amount: self.damage,
            damage_bits: self.damage_bits,
        }
    }
}

/// Cache-aligned ghost mirror of a legacy `edict_t` for zero-copy FFI sync.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GhostEdict {
    pub kinematics: KinematicsIr,
    pub bounds: BoundsIr,
    pub flags: u32,
    pub dead: u8,
    pub move_type: U6,
    pub dirty_mask: U14,
    pub payload_rel: RelPtr<u8, i16>,
}

impl Default for GhostEdict {
    fn default() -> Self {
        Self {
            kinematics: KinematicsIr::default(),
            bounds: BoundsIr::default(),
            flags: 0,
            dead: 0,
            move_type: U6::ZERO,
            dirty_mask: U14::ZERO,
            payload_rel: RelPtr::from_raw_offset(0),
        }
    }
}

const _: () = {
    assert!(core::mem::align_of::<GhostEdict>() == 64);
    assert!(core::mem::size_of::<GhostEdict>() == 128);
};

/// Fixed 2048-slot ghost edict table with a 2048-bit dirty bitmask (`[u64; 32]`).
#[derive(Debug, Clone)]
pub struct GhostEdictTable {
    edicts: Box<[GhostEdict; MAX_EDICTS]>,
    dirty_words: CacheAligned<[u64; DIRTY_WORDS]>,
}

const _: () = {
    assert!(core::mem::align_of::<CacheAligned<[u64; DIRTY_WORDS]>>() == 64);
};

impl Default for GhostEdictTable {
    fn default() -> Self {
        Self::new()
    }
}

impl GhostEdictTable {
    /// Allocates a zeroed 2048-slot [`GhostEdictTable`] on the heap (avoids stack overflow).
    #[must_use]
    pub fn new() -> Self {
        let vec = vec![GhostEdict::default(); MAX_EDICTS];
        let edicts: Box<[GhostEdict; MAX_EDICTS]> = vec
            .into_boxed_slice()
            .try_into()
            .expect("exact MAX_EDICTS length");
        Self {
            edicts,
            dirty_words: CacheAligned::new([0; DIRTY_WORDS]),
        }
    }

    /// Reads an immutable reference to the edict at `handle`.
    #[inline]
    #[must_use]
    pub fn get(&self, handle: EdictHandle) -> Option<&GhostEdict> {
        self.edicts.get(handle.index())
    }

    /// Marks `handle` as dirty with `mask_bits` and updates its kinematics.
    pub fn write_kinematics(
        &mut self,
        handle: EdictHandle,
        kinematics: KinematicsIr,
        mask_bits: u16,
    ) -> Result<(), FfiError> {
        let idx = handle.index();
        if idx >= MAX_EDICTS {
            return Err(FfiError::InvalidEdictIndex(handle.0));
        }
        self.edicts[idx].kinematics = kinematics;
        let combined =
            (self.edicts[idx].dirty_mask.to_u64() | u64::from(mask_bits)) & U14::MAX.to_u64();
        self.edicts[idx].dirty_mask = U14::from_u64(combined).unwrap_or(U14::MAX);
        self.mark_dirty(idx);
        Ok(())
    }

    #[inline]
    fn mark_dirty(&mut self, idx: usize) {
        let word = idx >> 6;
        let bit = idx & 63;
        self.dirty_words[word] |= 1u64 << bit;
    }

    /// Visits every dirty edict in O(popcount) using hardware `trailing_zeros()`, clearing dirty bits.
    pub fn drain_dirty<F: FnMut(EdictHandle, &mut GhostEdict)>(&mut self, mut visitor: F) -> usize {
        let mut count = 0;
        for word_idx in 0..DIRTY_WORDS {
            let mut word = self.dirty_words[word_idx];
            if word == 0 {
                continue;
            }
            self.dirty_words[word_idx] = 0;
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                word &= word - 1;
                let idx = (word_idx << 6) | bit;
                visitor(EdictHandle(idx as u16), &mut self.edicts[idx]);
                self.edicts[idx].dirty_mask = U14::ZERO;
                count += 1;
            }
        }
        count
    }

    /// Counts currently dirty edicts via hardware `count_ones()`.
    #[must_use]
    pub fn dirty_count(&self) -> usize {
        self.dirty_words
            .iter()
            .map(|w| w.count_ones() as usize)
            .sum()
    }
}

/// Evaluates a `TakeDamage` FFI call inside an unbreakable `abi-barrier` panic guard.
///
/// # Safety
/// `table` and `ctx` must be valid, non-null, aligned pointers for the duration of the call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goldsrc_ffi_take_damage(
    table: *mut GhostEdictTable,
    ctx: *const RawTakeDamageContext,
) -> i32 {
    let res: Result<i32, _> = catch_panic_barrier(
        "goldsrc_ffi_take_damage",
        PanicStrategy::ReturnError(-1),
        || {
            // SAFETY: `ctx` validity is guaranteed by caller; `ensure_non_null` checks null & alignment.
            let Ok(ctx_ref) = (unsafe { ensure_non_null(ctx, "ctx") }) else {
                return -1;
            };
            if table.is_null() {
                return -1;
            }
            // SAFETY: `table` is verified non-null and valid per caller contract.
            let table_ref = unsafe { &mut *table };

            if ctx_ref.target.index() >= MAX_EDICTS {
                return -2;
            }
            table_ref.mark_dirty(ctx_ref.target.index());
            0
        },
    );
    res.unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ghost_edict_table_dirty_bitmask() {
        let mut table = GhostEdictTable::new();
        let h1 = EdictHandle::new(5).unwrap();
        let h2 = EdictHandle::new(1029).unwrap();

        table
            .write_kinematics(
                h1,
                KinematicsIr {
                    origin: [1.0, 2.0, 3.0],
                    ..Default::default()
                },
                0x0001,
            )
            .unwrap();
        table
            .write_kinematics(
                h2,
                KinematicsIr {
                    origin: [10.0, 20.0, 30.0],
                    ..Default::default()
                },
                0x0002,
            )
            .unwrap();

        assert_eq!(table.dirty_count(), 2);
        let mut visited = Vec::new();
        let drained = table.drain_dirty(|h, edict| {
            visited.push((h, edict.kinematics.origin));
        });
        assert_eq!(drained, 2);
        assert_eq!(table.dirty_count(), 0);
        assert_eq!(visited[0].0, h1);
        assert_eq!(visited[1].0, h2);
    }

    #[test]
    #[allow(unsafe_code)]
    fn test_ffi_take_damage_barrier_rejects_null() {
        // SAFETY: Passing null pointers intentionally to test abi-barrier null guard.
        let ret = unsafe { goldsrc_ffi_take_damage(core::ptr::null_mut(), core::ptr::null()) };
        assert_eq!(ret, -1);
    }
}

//! Zero-allocation fixed ring buffer storing historical ticks for client prediction rollback.

/// Zero-allocation fixed ring buffer storing historical ticks for client prediction rollback.
#[derive(Debug, Clone)]
pub struct SnapshotBuffer<T: Copy + Default, const N: usize> {
    slots: [T; N],
    ticks: [u64; N],
    valid: [bool; N],
}

impl<T: Copy + Default, const N: usize> Default for SnapshotBuffer<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy + Default, const N: usize> SnapshotBuffer<T, N> {
    /// Creates an empty ring buffer with zero heap allocations.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: [T::default(); N],
            ticks: [0; N],
            valid: [false; N],
        }
    }

    /// Commits a snapshot state at `tick`, overwriting the oldest slot modulo `N`.
    pub fn push(&mut self, tick: u64, state: T) {
        if N == 0 {
            return;
        }
        let idx = (tick as usize) % N;
        self.slots[idx] = state;
        self.ticks[idx] = tick;
        self.valid[idx] = true;
    }

    /// Retrieves the committed snapshot for an exact `tick`, or `None` if evicted or unrecorded.
    #[must_use]
    pub fn get(&self, tick: u64) -> Option<&T> {
        if N == 0 {
            return None;
        }
        let idx = (tick as usize) % N;
        if self.valid[idx] && self.ticks[idx] == tick {
            Some(&self.slots[idx])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use goldsrc_formats_ir::KinematicsIr;

    #[test]
    fn test_snapshot_buffer_ring_rollback() {
        let mut buf: SnapshotBuffer<KinematicsIr, 64> = SnapshotBuffer::new();
        for t in 0..70u64 {
            let state = KinematicsIr {
                origin: [t as f32, 0.0, 0.0],
                ..Default::default()
            };
            buf.push(t, state);
        }
        assert!(buf.get(0).is_none());
        assert_eq!(buf.get(69).unwrap().origin[0], 69.0);
    }
}

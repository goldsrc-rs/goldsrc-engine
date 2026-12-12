//! Live [`AudioSink`] implementation backed by [`ChannelPool`].

use goldsrc_engine_api::AudioSink;

use crate::attenuation::spatialize_3d;
use crate::mixer::{ChannelPool, MAX_AUDIO_CHANNELS};

/// FNV-1a 64-bit hash for zero-allocation sound path matching.
#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Live [`AudioSink`] implementation scheduling 2D/3D sounds onto a 60-channel [`ChannelPool`].
#[derive(Debug, Clone)]
pub struct MixerAudioSink {
    pool: ChannelPool,
    listener_origin: [f32; 3],
    listener_right: [f32; 3],
    next_id: u32,
    slot_hashes: [Option<u64>; MAX_AUDIO_CHANNELS],
    slot_pitches: [f32; MAX_AUDIO_CHANNELS],
}

impl Default for MixerAudioSink {
    fn default() -> Self {
        Self::new()
    }
}

impl MixerAudioSink {
    /// Creates a new `MixerAudioSink` with an empty 60-channel pool and origin listener.
    #[must_use]
    pub fn new() -> Self {
        Self {
            pool: ChannelPool::new(),
            listener_origin: [0.0; 3],
            listener_right: [1.0, 0.0, 0.0],
            next_id: 1,
            slot_hashes: [None; MAX_AUDIO_CHANNELS],
            slot_pitches: [1.0; MAX_AUDIO_CHANNELS],
        }
    }

    /// Updates the listener position and right orientation vector for 3D spatialization.
    pub fn set_listener(&mut self, origin: [f32; 3], right: [f32; 3]) {
        self.listener_origin = origin;
        self.listener_right = right;
    }

    /// Returns the number of currently active channels.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.pool.active_count()
    }

    /// Returns a shared reference to the underlying [`ChannelPool`].
    #[must_use]
    pub const fn pool(&self) -> &ChannelPool {
        &self.pool
    }

    /// Returns the pitch recorded for a given channel slot, if active.
    #[must_use]
    pub fn slot_pitch(&self, slot_idx: usize) -> Option<f32> {
        if self.pool.get(slot_idx).is_some() {
            self.slot_pitches.get(slot_idx).copied()
        } else {
            None
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }
}

impl AudioSink for MixerAudioSink {
    fn play_sound_2d(&mut self, sound_path: &str, volume: f32, pitch: f32) {
        let id = self.alloc_id();
        let vol = volume.clamp(0.0, 1.0);
        if let Some(slot) = self.pool.allocate(id, 0, 0, vol, 1.0, 1.0) {
            self.slot_hashes[slot] = Some(fnv1a_64(sound_path.as_bytes()));
            self.slot_pitches[slot] = pitch.max(0.01);
        }
    }

    fn play_sound_3d(
        &mut self,
        sound_path: &str,
        position: [f32; 3],
        volume: f32,
        pitch: f32,
        attenuation: f32,
    ) {
        let dx = position[0] - self.listener_origin[0];
        let dy = position[1] - self.listener_origin[1];
        let dz = position[2] - self.listener_origin[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();

        let spatial = spatialize_3d(
            self.listener_origin,
            self.listener_right,
            position,
            volume.clamp(0.0, 1.0),
            attenuation.max(0.0),
        );
        let effective_vol = spatial.left_norm.max(spatial.right_norm);
        if effective_vol <= 0.0 {
            return;
        }

        let id = self.alloc_id();
        if let Some(slot) = self
            .pool
            .allocate(id, 0, 0, effective_vol, distance.max(1.0), 1.0)
        {
            self.slot_hashes[slot] = Some(fnv1a_64(sound_path.as_bytes()));
            self.slot_pitches[slot] = pitch.max(0.01);
        }
    }

    fn stop_sound(&mut self, sound_path: &str) {
        let target_hash = fnv1a_64(sound_path.as_bytes());
        for idx in 0..MAX_AUDIO_CHANNELS {
            if self.slot_hashes[idx] == Some(target_hash) {
                self.pool.release(idx);
                self.slot_hashes[idx] = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attenuation::ATTN_NORM;

    #[test]
    fn test_mixer_audio_sink_2d_3d_and_stop() {
        let mut sink = MixerAudioSink::new();
        sink.set_listener([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);

        sink.play_sound_2d("weapons/ak47-1.wav", 0.9, 1.0);
        assert_eq!(sink.active_count(), 1);
        assert_eq!(sink.slot_pitch(0), Some(1.0));

        sink.play_sound_3d(
            "player/pl_step1.wav",
            [100.0, 0.0, 0.0],
            0.8,
            1.05,
            ATTN_NORM,
        );
        assert_eq!(sink.active_count(), 2);

        // Beyond clip distance should be culled before channel allocation
        sink.play_sound_3d(
            "ambient/distant.wav",
            [5000.0, 0.0, 0.0],
            1.0,
            1.0,
            ATTN_NORM,
        );
        assert_eq!(sink.active_count(), 2);

        sink.stop_sound("weapons/ak47-1.wav");
        assert_eq!(sink.active_count(), 1);

        sink.stop_sound("player/pl_step1.wav");
        assert_eq!(sink.active_count(), 0);
    }
}

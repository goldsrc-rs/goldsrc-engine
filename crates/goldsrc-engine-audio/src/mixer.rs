//! 60-channel audio mixer with canonical priority stealing:
//! `Priority = (Volume / Distance) * ChannelWeight`.

/// Maximum concurrent active sound channels in GoldSrc.
pub const MAX_AUDIO_CHANNELS: usize = 60;

/// Active playback slot in the 60-channel audio pool.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioChannel {
    pub id: u32,
    pub entity_index: i32,
    pub channel_slot: u8,
    pub volume: f32,
    pub distance: f32,
    pub channel_weight: f32,
    pub priority: f32,
}

/// Computes canonical channel priority: `(Volume / Distance) * ChannelWeight`.
///
/// Distance is clamped to `>= 1.0` to avoid division by zero at the listener origin.
#[inline]
#[must_use]
pub fn compute_channel_priority(volume: f32, distance: f32, channel_weight: f32) -> f32 {
    let safe_dist = distance.max(1.0);
    (volume.max(0.0) / safe_dist) * channel_weight.max(0.0)
}

/// Fixed-capacity 60-channel audio pool with priority-based channel stealing.
#[derive(Debug, Clone)]
pub struct ChannelPool {
    channels: Vec<Option<AudioChannel>>,
}

impl Default for ChannelPool {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelPool {
    /// Creates an empty 60-channel pool.
    #[must_use]
    pub fn new() -> Self {
        Self {
            channels: vec![None; MAX_AUDIO_CHANNELS],
        }
    }

    /// Returns the number of currently active channels.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.channels.iter().filter(|c| c.is_some()).count()
    }

    /// Allocates or steals a channel slot for the incoming sound.
    ///
    /// - Reuses an existing slot with matching `(entity_index, channel_slot)` if `entity_index > 0`.
    /// - Otherwise claims the first free slot.
    /// - If all 60 channels are active, steals the lowest-priority channel iff the new sound
    ///   has strictly higher priority. Returns `Some(slot_index)` on success, or `None` if dropped.
    pub fn allocate(
        &mut self,
        id: u32,
        entity_index: i32,
        channel_slot: u8,
        volume: f32,
        distance: f32,
        channel_weight: f32,
    ) -> Option<usize> {
        let priority = compute_channel_priority(volume, distance, channel_weight);
        let new_chan = AudioChannel {
            id,
            entity_index,
            channel_slot,
            volume,
            distance,
            channel_weight,
            priority,
        };

        // 1. Override same entity + channel slot
        if entity_index > 0 {
            for (idx, slot) in self.channels.iter_mut().enumerate() {
                if let Some(existing) = slot
                    && existing.entity_index == entity_index
                    && existing.channel_slot == channel_slot
                {
                    *slot = Some(new_chan);
                    return Some(idx);
                }
            }
        }

        // 2. First free slot
        for (idx, slot) in self.channels.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(new_chan);
                return Some(idx);
            }
        }

        // 3. Priority stealing among all 60 occupied channels
        let mut lowest_idx = None;
        let mut lowest_prio = f32::MAX;
        for (idx, slot) in self.channels.iter().enumerate() {
            if let Some(existing) = slot
                && existing.priority < lowest_prio
            {
                lowest_prio = existing.priority;
                lowest_idx = Some(idx);
            }
        }

        if let Some(idx) = lowest_idx
            && priority > lowest_prio
        {
            self.channels[idx] = Some(new_chan);
            return Some(idx);
        }

        None
    }

    /// Releases a channel slot.
    pub fn release(&mut self, slot_idx: usize) {
        if let Some(slot) = self.channels.get_mut(slot_idx) {
            *slot = None;
        }
    }

    /// Returns a reference to the channel at `slot_idx`.
    #[must_use]
    pub fn get(&self, slot_idx: usize) -> Option<&AudioChannel> {
        self.channels.get(slot_idx).and_then(Option::as_ref)
    }
}

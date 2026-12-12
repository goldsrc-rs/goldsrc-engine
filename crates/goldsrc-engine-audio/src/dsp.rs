//! GoldSrc DSP effects: 29 room reverb presets (`room_type` 0..=28) and
//! underwater 6-tap FIR low-pass filter.

/// Total number of canonical GoldSrc `room_type` reverb presets (0..=28).
pub const NUM_ROOM_REVERB_PRESETS: usize = 29;

/// Canonical GoldSrc environmental reverb preset parameters (`sx_presets` / `room_type`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomReverbPreset {
    pub id: u8,
    pub name: &'static str,
    /// Primary delay time in milliseconds (`dly1`).
    pub delay_ms: f32,
    /// Delay feedback gain (`0.0..1.0`).
    pub feedback: f32,
    /// Low-pass damping factor (`0.0..1.0`).
    pub lowpass_gain: f32,
    /// Stereo/chorus modulation depth.
    pub mod_depth: f32,
}

/// 29 canonical GoldSrc room reverb presets (`room_type` 0..=28).
pub const ROOM_REVERB_PRESETS: [RoomReverbPreset; NUM_ROOM_REVERB_PRESETS] = [
    RoomReverbPreset {
        id: 0,
        name: "Off",
        delay_ms: 0.0,
        feedback: 0.0,
        lowpass_gain: 0.0,
        mod_depth: 0.0,
    },
    RoomReverbPreset {
        id: 1,
        name: "Generic",
        delay_ms: 65.0,
        feedback: 0.35,
        lowpass_gain: 0.50,
        mod_depth: 0.10,
    },
    RoomReverbPreset {
        id: 2,
        name: "Metal Small",
        delay_ms: 22.0,
        feedback: 0.45,
        lowpass_gain: 0.25,
        mod_depth: 0.05,
    },
    RoomReverbPreset {
        id: 3,
        name: "Metal Medium",
        delay_ms: 42.0,
        feedback: 0.52,
        lowpass_gain: 0.30,
        mod_depth: 0.08,
    },
    RoomReverbPreset {
        id: 4,
        name: "Metal Large",
        delay_ms: 78.0,
        feedback: 0.58,
        lowpass_gain: 0.35,
        mod_depth: 0.12,
    },
    RoomReverbPreset {
        id: 5,
        name: "Tunnel Small",
        delay_ms: 35.0,
        feedback: 0.48,
        lowpass_gain: 0.55,
        mod_depth: 0.06,
    },
    RoomReverbPreset {
        id: 6,
        name: "Tunnel Medium",
        delay_ms: 68.0,
        feedback: 0.55,
        lowpass_gain: 0.60,
        mod_depth: 0.10,
    },
    RoomReverbPreset {
        id: 7,
        name: "Tunnel Large",
        delay_ms: 110.0,
        feedback: 0.62,
        lowpass_gain: 0.65,
        mod_depth: 0.14,
    },
    RoomReverbPreset {
        id: 8,
        name: "Chamber Small",
        delay_ms: 40.0,
        feedback: 0.44,
        lowpass_gain: 0.45,
        mod_depth: 0.08,
    },
    RoomReverbPreset {
        id: 9,
        name: "Chamber Medium",
        delay_ms: 72.0,
        feedback: 0.50,
        lowpass_gain: 0.50,
        mod_depth: 0.12,
    },
    RoomReverbPreset {
        id: 10,
        name: "Chamber Large",
        delay_ms: 120.0,
        feedback: 0.58,
        lowpass_gain: 0.55,
        mod_depth: 0.16,
    },
    RoomReverbPreset {
        id: 11,
        name: "Bright Small",
        delay_ms: 30.0,
        feedback: 0.40,
        lowpass_gain: 0.20,
        mod_depth: 0.05,
    },
    RoomReverbPreset {
        id: 12,
        name: "Bright Medium",
        delay_ms: 58.0,
        feedback: 0.46,
        lowpass_gain: 0.22,
        mod_depth: 0.09,
    },
    RoomReverbPreset {
        id: 13,
        name: "Bright Large",
        delay_ms: 95.0,
        feedback: 0.52,
        lowpass_gain: 0.25,
        mod_depth: 0.12,
    },
    RoomReverbPreset {
        id: 14,
        name: "Water 1",
        delay_ms: 85.0,
        feedback: 0.60,
        lowpass_gain: 0.85,
        mod_depth: 0.35,
    },
    RoomReverbPreset {
        id: 15,
        name: "Water 2",
        delay_ms: 115.0,
        feedback: 0.65,
        lowpass_gain: 0.88,
        mod_depth: 0.42,
    },
    RoomReverbPreset {
        id: 16,
        name: "Water 3",
        delay_ms: 150.0,
        feedback: 0.70,
        lowpass_gain: 0.90,
        mod_depth: 0.50,
    },
    RoomReverbPreset {
        id: 17,
        name: "Concrete Small",
        delay_ms: 36.0,
        feedback: 0.42,
        lowpass_gain: 0.40,
        mod_depth: 0.05,
    },
    RoomReverbPreset {
        id: 18,
        name: "Concrete Medium",
        delay_ms: 66.0,
        feedback: 0.48,
        lowpass_gain: 0.45,
        mod_depth: 0.08,
    },
    RoomReverbPreset {
        id: 19,
        name: "Concrete Large",
        delay_ms: 108.0,
        feedback: 0.55,
        lowpass_gain: 0.50,
        mod_depth: 0.11,
    },
    RoomReverbPreset {
        id: 20,
        name: "Big 1",
        delay_ms: 140.0,
        feedback: 0.58,
        lowpass_gain: 0.52,
        mod_depth: 0.15,
    },
    RoomReverbPreset {
        id: 21,
        name: "Big 2",
        delay_ms: 180.0,
        feedback: 0.62,
        lowpass_gain: 0.56,
        mod_depth: 0.18,
    },
    RoomReverbPreset {
        id: 22,
        name: "Big 3",
        delay_ms: 220.0,
        feedback: 0.66,
        lowpass_gain: 0.60,
        mod_depth: 0.22,
    },
    RoomReverbPreset {
        id: 23,
        name: "Cavern Small",
        delay_ms: 95.0,
        feedback: 0.60,
        lowpass_gain: 0.65,
        mod_depth: 0.18,
    },
    RoomReverbPreset {
        id: 24,
        name: "Cavern Medium",
        delay_ms: 145.0,
        feedback: 0.66,
        lowpass_gain: 0.70,
        mod_depth: 0.24,
    },
    RoomReverbPreset {
        id: 25,
        name: "Cavern Large",
        delay_ms: 210.0,
        feedback: 0.72,
        lowpass_gain: 0.74,
        mod_depth: 0.30,
    },
    RoomReverbPreset {
        id: 26,
        name: "Weirdo 1",
        delay_ms: 125.0,
        feedback: 0.75,
        lowpass_gain: 0.35,
        mod_depth: 0.65,
    },
    RoomReverbPreset {
        id: 27,
        name: "Weirdo 2",
        delay_ms: 175.0,
        feedback: 0.78,
        lowpass_gain: 0.40,
        mod_depth: 0.75,
    },
    RoomReverbPreset {
        id: 28,
        name: "Weirdo 3",
        delay_ms: 240.0,
        feedback: 0.82,
        lowpass_gain: 0.45,
        mod_depth: 0.85,
    },
];

/// Returns the reverb preset for a GoldSrc `room_type` index (`0..=28`), falling back to `Off` (`0`).
#[must_use]
pub const fn room_reverb_preset(room_type: u8) -> &'static RoomReverbPreset {
    let idx = if (room_type as usize) < NUM_ROOM_REVERB_PRESETS {
        room_type as usize
    } else {
        0
    };
    &ROOM_REVERB_PRESETS[idx]
}

/// Canonical 6-tap symmetric FIR low-pass filter coefficients for underwater audio muffling.
pub const UNDERWATER_FIR_TAPS: [f32; 6] = [0.05, 0.12, 0.33, 0.33, 0.12, 0.05];

/// Stateful 6-tap FIR low-pass filter for underwater (`waterlevel == 3`) audio processing.
#[derive(Debug, Clone, Default)]
pub struct UnderwaterFirFilter {
    history: [f32; 6],
    cursor: usize,
}

impl UnderwaterFirFilter {
    /// Creates a zero-initialized 6-tap underwater FIR filter.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            history: [0.0; 6],
            cursor: 0,
        }
    }

    /// Resets the filter delay line.
    pub fn reset(&mut self) {
        self.history = [0.0; 6];
        self.cursor = 0;
    }

    /// Processes a single audio sample through the 6-tap FIR low-pass filter.
    #[inline]
    pub fn process_sample(&mut self, input: f32) -> f32 {
        self.history[self.cursor] = input;
        let mut acc = 0.0f32;
        for (i, &coeff) in UNDERWATER_FIR_TAPS.iter().enumerate() {
            let idx = (self.cursor + 6 - i) % 6;
            acc += self.history[idx] * coeff;
        }
        self.cursor = (self.cursor + 1) % 6;
        acc
    }

    /// Processes an in-place mono sample buffer.
    pub fn process_buffer(&mut self, samples: &mut [f32]) {
        for s in samples.iter_mut() {
            *s = self.process_sample(*s);
        }
    }
}

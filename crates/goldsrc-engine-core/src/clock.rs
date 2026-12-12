//! Deterministic simulation clock implementing [`goldsrc_engine_api::Clock`].

use goldsrc_engine_api::Clock;

/// Deterministic fixed-step simulation clock.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineClock {
    now_secs: f64,
    tick: u64,
    delta_secs: f32,
}

impl Default for EngineClock {
    fn default() -> Self {
        Self::new(1.0 / 100.0)
    }
}

impl EngineClock {
    /// Creates a new simulation clock initialized at tick 0 with the given fixed `delta_secs`.
    #[must_use]
    pub const fn new(delta_secs: f32) -> Self {
        Self {
            now_secs: 0.0,
            tick: 0,
            delta_secs,
        }
    }

    /// Advances the clock to `target_tick` by `dt` seconds.
    #[inline(always)]
    pub fn advance_to(&mut self, target_tick: u64, dt: f32) {
        self.tick = target_tick;
        self.delta_secs = dt;
        self.now_secs += f64::from(dt);
    }

    /// Advances the clock by one tick of `dt` seconds.
    #[inline(always)]
    pub fn step(&mut self, dt: f32) {
        self.tick = self.tick.saturating_add(1);
        self.delta_secs = dt;
        self.now_secs += f64::from(dt);
    }

    /// Resets the clock back to tick 0 and 0.0 seconds.
    #[inline(always)]
    pub fn reset(&mut self) {
        self.now_secs = 0.0;
        self.tick = 0;
    }
}

impl Clock for EngineClock {
    #[inline(always)]
    fn now_secs(&self) -> f64 {
        self.now_secs
    }

    #[inline(always)]
    fn delta_secs(&self) -> f32 {
        self.delta_secs
    }

    #[inline(always)]
    fn current_tick(&self) -> u64 {
        self.tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_clock_advances_deterministically() {
        let mut clock = EngineClock::new(0.01);
        assert_eq!(clock.current_tick(), 0);
        assert!((clock.now_secs() - 0.0).abs() < f64::EPSILON);
        assert!((clock.delta_secs() - 0.01).abs() < f32::EPSILON);

        clock.step(0.01);
        clock.step(0.02);
        assert_eq!(clock.current_tick(), 2);
        assert!((clock.now_secs() - 0.03).abs() < 1e-9);
        assert!((clock.delta_secs() - 0.02).abs() < f32::EPSILON);

        clock.advance_to(42, 0.01);
        assert_eq!(clock.current_tick(), 42);
        assert!((clock.now_secs() - 0.04).abs() < 1e-9);
    }
}

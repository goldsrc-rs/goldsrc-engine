//! Audio emitter SPI contract.

/// Abstract audio emitter service for playing sound effects and ambient tracks.
pub trait AudioSink {
    /// Plays a one-shot 2D spatialized or UI sound effect.
    fn play_sound_2d(&mut self, sound_path: &str, volume: f32, pitch: f32);

    /// Plays a 3D positioned sound effect in the world.
    fn play_sound_3d(
        &mut self,
        sound_path: &str,
        position: [f32; 3],
        volume: f32,
        pitch: f32,
        attenuation: f32,
    );

    /// Stops any active instance of the designated sound.
    fn stop_sound(&mut self, sound_path: &str);
}

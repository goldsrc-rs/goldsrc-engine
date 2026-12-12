//! UI / HUD rendering backend SPI contract.

use crate::rules::RadarMarkerIr;

/// Abstract UI / HUD backend implemented by frontends (e.g. `GoldSrcHub.rs` VGUI2/HUD).
pub trait UiBackend {
    /// Begins a 2D UI frame with viewport dimensions in physical pixels.
    fn begin_frame(&mut self, width: u32, height: u32);

    /// Submits a radar marker to the HUD renderer.
    fn draw_radar_marker(&mut self, marker: &RadarMarkerIr);

    /// Finishes the UI frame and flushes draw lists.
    fn end_frame(&mut self);
}

//! Spatial query SPI contracts for world geometry and entity hulls.

pub use goldsrc_formats_ir::{LadderContact, TraceResult};

/// Abstract spatial query provider for world geometry and entity hulls.
pub trait WorldTrace {
    /// Traces an AABB hull from `start` to `end` against the world and all active solid brush entities.
    fn trace_player_hull(&self, start: [f32; 3], end: [f32; 3], hull_idx: u32) -> TraceResult;

    /// Tests whether the designated player hull intersects any solid world or brush geometry at `pos`.
    /// Returns `Some(hit_entity)` if inside solid (0 for worldspawn, entity_id for brush entity), or `None` if free.
    fn test_player_position(&self, pos: [f32; 3], hull_idx: u32) -> Option<u32>;

    /// Probes for contact with a ladder entity (`func_ladder`) intersecting the player hull.
    fn find_ladder(&self, _origin: [f32; 3], _hull_idx: u32) -> Option<LadderContact> {
        None
    }

    /// Samples BSP leaf contents at `point` (e.g. `CONTENTS_EMPTY`, `CONTENTS_WATER`).
    fn point_contents(&self, _point: [f32; 3]) -> i32 {
        goldsrc_formats_ir::CONTENTS_EMPTY
    }
}

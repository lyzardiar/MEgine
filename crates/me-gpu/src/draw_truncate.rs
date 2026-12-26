/// A frame-wide inclusive draw limit. The event that reaches the limit is still encoded.
#[derive(Default)]
pub struct DrawTruncateCursor {
    next: u32,
    through: Option<u32>,
}

impl DrawTruncateCursor {
    pub fn through(event_id: u32) -> Self { Self { next: 0, through: Some(event_id) } }
    pub fn next_event(&self) -> u32 { self.next }
    pub fn stopped(&self) -> bool { self.through.is_some_and(|last| self.next > last) }

    /// Advance only after a real clear or draw has been encoded.
    pub fn record(&mut self) -> Option<u32> {
        if self.stopped() { return None; }
        let event = self.next;
        self.next = event.checked_add(1).expect("draw event index overflow");
        Some(event)
    }
}

/// CPU-side identity carried by a source quad. Entity bits retain the generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OrderedQuadSource {
    pub entity_bits: u64,
    pub sprite_guid: Option<me_base::AssetGuid>,
    pub sprite_slice_id: u32,
    pub sprite_sort_key: Option<(i32, i32, i32, u32)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OrderedParticleQuad2D {
    pub ordinal: u64,
    pub frame_index: Option<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct OrderedQuadDebugSource {
    pub quad: OrderedQuadSource,
    pub particle_2d: Option<OrderedParticleQuad2D>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub enum OrderedQuadKind { Solid, Sprite, Glyph, Missing, Trail, LineRenderer2D }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrderedDrawSource {
    /// A range in the same instance buffer and index space as the actual draw.
    pub instances: std::ops::Range<u32>,
    pub kind: OrderedQuadKind,
    pub source: OrderedQuadSource,
    pub particle_2d: Option<OrderedParticleQuad2D>,
    /// Lightmap slice encoded in the submitted instances, when lighting is enabled.
    pub lightmap_slice: Option<u8>,
}

/// Debug information for an ordered draw or an atomic Canvas mask boundary.
pub struct OrderedDrawInfo {
    pub vertices: std::ops::Range<u32>,
    pub instances: std::ops::Range<u32>,
    pub texture_page: usize,
    /// Normal texture binding page when the batch contains a directional Sprite.
    pub normal_texture_page: Option<usize>,
    /// Solid, sprite, glyph, and missing sprite source quads, in that order.
    pub quads_by_kind: [u32; 4],
    pub sources: Vec<OrderedDrawSource>,
    pub cpu_encode_us: f64,
    pub stencil: Option<crate::CanvasStencilState>,
}

/// An actual six-vertex draw_indirect command. Its visible count remains GPU-resident.
pub struct OrderedParticleDrawInfo {
    pub indirect_offset: u64,
    pub first_instance: u32,
    pub capacity: u32,
    pub texture_page: usize,
    pub blend: crate::QuadBlend,
    pub source: Option<OrderedQuadSource>,
    pub cpu_encode_us: f64,
}

pub trait OrderedDrawObserver {
    /// Called immediately before an ordered render pass is encoded.
    fn begin_pass(&mut self) -> Option<wgpu::RenderPassTimestampWrites<'_>> { None }

    fn captures_draw_events(&self) -> bool { true }
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool;

    fn draw_particle_indirect(&mut self, draw: OrderedParticleDrawInfo) -> bool {
        let first = draw.first_instance;
        self.draw(OrderedDrawInfo { vertices: 0..6, instances: first..first, texture_page: draw.texture_page, normal_texture_page: None, stencil: None,
            quads_by_kind: [0; 4], sources: Vec::new(), cpu_encode_us: draw.cpu_encode_us })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_cursor_can_stop_at_first_and_last_events() {
        for limit in [0, 3] {
            let mut cursor = DrawTruncateCursor::through(limit);
            for event in 0..=limit {
                assert!(!cursor.stopped());
                assert_eq!(cursor.record(), Some(event));
            }
            assert!(cursor.stopped());
            assert_eq!(cursor.record(), None);
            assert_eq!(cursor.next_event(), limit + 1);
        }
    }
}

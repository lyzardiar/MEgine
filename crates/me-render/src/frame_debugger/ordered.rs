use super::{CaptureRun, EventSourceSummary, FrameEventKind, FrameTrace, Particle2dDrawEvidence, PipelineStateSummary, QuadSourceSpan, WorldSpriteMaskEvent};
use me_gpu::{CanvasStencilState, OrderedDrawInfo};

impl FrameTrace<'_, '_> {
    pub(super) fn record_ordered_draw(&mut self, stage: &'static str, draw: OrderedDrawInfo) {
        self.record_ordered_draw_with_mask(stage, draw, None);
    }

    pub(super) fn record_ordered_draw_with_mask(&mut self, stage: &'static str, draw: OrderedDrawInfo,
        mask: Option<(crate::SpriteMaskSortPair, crate::SpriteMaskInteraction)>,
    ) {
        let projected = draw.vertices.end == 3;
        let pipeline = if projected { "me-gpu-ordered-projected-pipeline" } else { "me-gpu-ordered-quad-pipeline" };
        let pipeline = draw.stencil.map_or(pipeline, CanvasStencilState::pipeline_label);
        let stage = match draw.stencil {
            Some(CanvasStencilState::Push { .. }) => "canvas_mask_push",
            Some(CanvasStencilState::Pop { .. }) => "canvas_mask_pop",
            Some(CanvasStencilState::Read(depth)) if depth > 0 => "canvas_masked_draw",
            _ => stage,
        };
        let event = self.record(FrameEventKind::Draw { vertices: (draw.vertices.start, draw.vertices.end), instances: (draw.instances.start, draw.instances.end) },
            stage, pipeline, || {
                let [solid_quads, sprite_quads, glyph_quads, missing_quads] = draw.quads_by_kind;
                EventSourceSummary::QuadBatch { space: if stage == "world_sprite_batch" { "World".into() } else { "Screen".into() },
                    texture_page: draw.texture_page, normal_texture_page: draw.normal_texture_page,
                    instance_count: draw.instances.end - draw.instances.start, solid_quads, sprite_quads, glyph_quads, missing_quads }
            }, || PipelineStateSummary {
                blend_mode: if draw.stencil.is_some_and(|state| !state.writes_color()) { "Color writes disabled" } else { "Alpha" }.into(),
                topology: Some(if projected { "TriangleList" } else { "TriangleStrip" }.into()),
                stencil_reference: draw.stencil.map(CanvasStencilState::reference),
                stencil_write_mask: draw.stencil.map(|state| if state.writes() { 0xff } else { 0 }),
                world_sprite_mask: mask.map(|(sort_pair, mode)| WorldSpriteMaskEvent {
                    attachment: "world_sprite_mask_coverage".into(), sort_pair, interaction: Some(mode), samples: Vec::new(),
                }),
                bindings: ["View projection".into(), format!("Sprite texture page {}", draw.texture_page), "Glyph atlas".into()].into_iter()
                    .chain(draw.normal_texture_page.map(|page| format!("Sprite normal texture page {page}")))
                    .chain(mask.map(|_| "World Sprite Mask coverage (read only)".into())).collect(),
                ..Default::default()
            }, draw.cpu_encode_us);
        let Some(event) = event else { return };
        let event_id = event.event_id;
        event.quad_sources = draw.sources.iter().map(|span| QuadSourceSpan {
            instances: (span.instances.start, span.instances.end), kind: format!("{:?}", span.kind), entity_bits: span.source.entity_bits,
            sprite_guid: span.source.sprite_guid, sprite_slice_id: span.source.sprite_slice_id, sprite_sort_key: span.source.sprite_sort_key,
            lightmap_slice: span.lightmap_slice, world_sort_path: Vec::new(), scene_record_id: None,
        }).collect();
        if let CaptureRun::Capture { report, .. } = &mut self.run {
            report.particle_2d_order.extend(draw.sources.into_iter().filter_map(|span| {
                let particle = span.particle_2d?;
                Some(Particle2dDrawEvidence { event_id, instances: (span.instances.start, span.instances.end), emitter_entity_bits: span.source.entity_bits,
                    ordinal: particle.ordinal, sort_key: span.source.sprite_sort_key, frame_index: particle.frame_index })
            }));
        }
    }
}

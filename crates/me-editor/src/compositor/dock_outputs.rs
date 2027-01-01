//! Map disjoint virtual UI coordinates to physical swapchain attachments.
//! Content geometry stays intact at a window edge, so glyph UVs, shadows,
//! rounded corners and viewport projections retain their original scale.
use super::EditorCompositor;
use me_gpu::{SdfRectInstance, TextQuadInstance, wgpu};
use me_ui::{PaintOutput, UiRect, ViewportSlotRect};

impl EditorCompositor {
    pub(crate) fn set_dock_outputs(&mut self, outputs: Vec<(UiRect, wgpu::TextureView)>) {
        self.dock_outputs = outputs;
        self.skip_primary = false;
    }

    /// Omit the primary surface from this presentation. The original main
    /// dimensions remain valid for building the shared editor workspace.
    pub(crate) fn skip_primary_output(&mut self) {
        self.skip_primary = true;
    }

    // Debugger/picker geometry lives in workspace coordinates, while visibility
    // depends on the physical outputs actually acquired for this frame.
    pub(super) fn diagnostic_slots(
        &self,
        paint: &PaintOutput,
        main: [u32; 2],
    ) -> Option<PaintOutput> {
        if self.dock_outputs.is_empty() && !self.skip_primary {
            return None;
        }
        let primary = rect([0., 0., main[0] as f32, main[1] as f32]);
        let mut visible = PaintOutput::default();
        for slot in &paint.viewports {
            if !matches!(slot.view_id, 0 | 2 | super::PREVIEW_VIEW_ID) {
                continue;
            }
            let clip = paint
                .viewport_clips
                .iter()
                .find(|(id, _)| *id == slot.view_id)
                .map_or(slot.rect, |(_, clip)| *clip);
            let clipped = intersect(slot.rect, clip).and_then(|content| {
                (!self.skip_primary)
                    .then_some(&primary)
                    .into_iter()
                    .chain(self.dock_outputs.iter().map(|(r, _)| r))
                    .find_map(|host| intersect(content, *host))
            });
            if let Some(clip) = clipped {
                visible.viewports.push(*slot);
                visible.viewport_clips.push((slot.view_id, clip));
            }
        }
        Some(visible)
    }

    pub(super) fn virtual_extent(&self, main: [u32; 2]) -> [u32; 2] {
        self.dock_outputs.iter().fold(
            if self.skip_primary { [0; 2] } else { main },
            |[w, h], (r, _)| {
                [
                    w.max((r.x + r.width).ceil() as u32),
                    h.max((r.y + r.height).ceil() as u32),
                ]
            },
        )
    }
}

// An empty list keeps the existing single-window paint and draw path allocation-free.
pub(super) fn hosts(
    main: Option<[u32; 2]>,
    outputs: &[(UiRect, wgpu::TextureView)],
) -> Vec<UiRect> {
    if outputs.is_empty() {
        return Vec::new();
    }
    main.map(|main| UiRect {
        x: 0.0,
        y: 0.0,
        width: main[0] as f32,
        height: main[1] as f32,
    })
    .into_iter()
    .chain(outputs.iter().map(|(r, _)| *r))
    .collect()
}

fn rect([x, y, width, height]: [f32; 4]) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

pub(super) fn shifted(r: UiRect, host: UiRect) -> UiRect {
    UiRect {
        x: r.x - host.x,
        y: r.y - host.y,
        ..r
    }
}

fn intersect(a: UiRect, b: UiRect) -> Option<UiRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let w = (a.x + a.width).min(b.x + b.width) - x;
    let h = (a.y + a.height).min(b.y + b.height) - y;
    (w > 0.0 && h > 0.0).then(|| rect([x, y, w, h]))
}

fn local_geometry(bounds: &mut [f32; 4], clip: &mut [f32; 4], host: UiRect, pad: f32) -> bool {
    let effective = if clip[2] > 0.0 && clip[3] > 0.0 {
        let Some(clipped) = intersect(rect(*clip), host) else {
            return false;
        };
        clipped
    } else {
        host
    };
    let [x, y, w, h] = *bounds;
    if intersect(
        rect([x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad]),
        effective,
    )
    .is_none()
    {
        return false;
    }
    bounds[0] -= host.x;
    bounds[1] -= host.y;
    *clip = [
        effective.x - host.x,
        effective.y - host.y,
        effective.width,
        effective.height,
    ];
    true
}

pub(super) fn local_text(items: &[TextQuadInstance], host: UiRect) -> Vec<TextQuadInstance> {
    items
        .iter()
        .copied()
        .filter_map(|mut item| {
            local_geometry(&mut item.bounds, &mut item.clip_rect, host, 0.0).then_some(item)
        })
        .collect()
}

fn local_rects(items: &[SdfRectInstance], host: UiRect) -> Vec<SdfRectInstance> {
    items
        .iter()
        .copied()
        .filter_map(|mut item| {
            // Match the expanded rectangle emitted by sdf_ui's vertex shader.
            local_geometry(
                &mut item.bounds,
                &mut item.clip_rect,
                host,
                item.shadow_blur * 2.0 + item.shadow_offset_x.abs().max(item.shadow_offset_y.abs()) + 2.0,
            )
            .then_some(item)
        })
        .collect()
}

pub(super) fn local_paint(paint: &PaintOutput, host: UiRect) -> PaintOutput {
    let viewports: Vec<_> = paint
        .viewports
        .iter()
        .filter(|s| intersect(s.rect, host).is_some())
        .map(|s| ViewportSlotRect {
            view_id: s.view_id,
            rect: shifted(s.rect, host),
        })
        .collect();
    let local_ids: std::collections::HashSet<_> = viewports.iter().map(|s| s.view_id).collect();
    PaintOutput {
        sdf_rects: local_rects(&paint.sdf_rects, host),
        overlay_sdf_rects: local_rects(&paint.overlay_sdf_rects, host),
        popup_sdf_rects: local_rects(&paint.popup_sdf_rects, host),
        text_quads: local_text(&paint.text_quads, host),
        overlay_text_quads: local_text(&paint.overlay_text_quads, host),
        popup_text_quads: local_text(&paint.popup_text_quads, host),
        // Preserve empty/outside clips for local slots. Dropping one enables a
        // full-slot fallback in preview drawers and would expose hidden rows.
        viewport_clips: paint
            .viewport_clips
            .iter()
            .filter(|(id, _)| local_ids.contains(id))
            .map(|(id, clip)| (*id, shifted(*clip, host)))
            .collect(),
        floating_viewports: paint
            .floating_viewports
            .iter()
            .copied()
            .filter(|id| local_ids.contains(id))
            .collect(),
        viewports,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dock_output_receives_its_own_base_and_popup_pixels() {
        use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let main = OffscreenCaptureTarget::new(&gpu, 64, 48);
        let dock = OffscreenCaptureTarget::new(&gpu, 80, 40);
        let mut comp = EditorCompositor::new(gpu.clone(), main.format);
        let shape = |bounds, fill_color| SdfRectInstance {
            bounds,
            fill_color,
            corner_radii: [0.; 4],
            border_color: [0.; 4],
            clip_rect: [0.; 4],
            border_width: 0.,
            shadow_blur: 0.,
            shadow_offset_x: 0.,
            shadow_offset_y: 0.,
            ..Default::default()
        };
        let paint = PaintOutput {
            sdf_rects: vec![
                shape([0., 0., 64., 48.], [1., 0., 0., 1.]),
                shape([32768., 10., 80., 40.], [0., 1., 0., 1.]),
            ],
            popup_sdf_rects: vec![shape([32790., 24., 24., 14.], [0., 0., 1., 1.])],
            ..Default::default()
        };
        comp.set_dock_outputs(vec![(rect([32768., 10., 80., 40.]), dock.view.clone())]);
        comp.render_frame(&[], Default::default(), false, &paint, &main.view, [64, 48]);
        assert!(comp.dock_outputs.is_empty());
        let primary = main.readback_rgba8(&gpu).unwrap();
        let detached = dock.readback_rgba8(&gpu).unwrap();
        let pixel = |data: &[u8], stride: usize, x, y| {
            let offset: usize = 4 * (stride * y + x);
            [data[offset], data[offset + 1], data[offset + 2]]
        };
        assert_eq!(pixel(&primary, 64, 32, 20), [255, 0, 0]);
        assert_eq!(pixel(&detached, 80, 8, 8), [0, 255, 0]);
        assert_eq!(pixel(&detached, 80, 32, 20), [0, 0, 255]);

        let mut paint = paint;
        paint.sdf_rects[0].fill_color = [0., 0., 1., 1.];
        paint.sdf_rects[1].fill_color = [1., 1., 0., 1.];
        paint.viewports = vec![
            ViewportSlotRect {
                view_id: 0,
                rect: rect([0., 0., 60., 48.]),
            },
            ViewportSlotRect {
                view_id: 2,
                rect: rect([32768., 10., 80., 40.]),
            },
        ];
        comp.set_dock_outputs(vec![(rect([32768., 10., 80., 40.]), dock.view.clone())]);
        comp.skip_primary_output();
        let diagnostic = comp.diagnostic_slots(&paint, [64, 48]).unwrap();
        assert_eq!(diagnostic.viewports.len(), 1);
        assert_eq!(diagnostic.viewports[0].view_id, 2);

        // A distinct placeholder exposes any unintended write to that view.
        comp.render_frame(&[], Default::default(), false, &paint, &main.view, [64, 48]);
        assert_eq!(main.readback_rgba8(&gpu).unwrap(), primary);
        assert_eq!(
            pixel(&dock.readback_rgba8(&gpu).unwrap(), 80, 8, 8),
            [255, 255, 0]
        );
        assert!(!comp.skip_primary && comp.dock_outputs.is_empty());

        // Presentation resumes on the original surface as soon as it recovers.
        comp.render_frame(&[], Default::default(), false, &paint, &main.view, [64, 48]);
        assert_eq!(
            pixel(&main.readback_rgba8(&gpu).unwrap(), 64, 32, 20),
            [0, 0, 255]
        );
    }

    #[test]
    fn detached_paint_keeps_clipped_uvs_and_local_popup_layers() {
        let host = rect([32768., 10., 96., 64.]);
        let glyph = TextQuadInstance {
            bounds: [32766., 17., 8., 14.],
            clip_rect: [32769., 17., 6., 12.],
            uv_rect: [0.2, 0.3, 0.4, 0.5],
            color: [1.; 4],
        };
        let paint = PaintOutput {
            popup_text_quads: vec![
                glyph,
                TextQuadInstance {
                    bounds: [1., 3., 8., 14.],
                    clip_rect: [0.; 4],
                    ..glyph
                },
            ],
            viewports: vec![ViewportSlotRect {
                view_id: 2,
                rect: rect([32767., 9., 80., 40.]),
            }],
            viewport_clips: vec![(2, rect([32770., 11., 65., 22.]))],
            ..Default::default()
        };
        let local = local_paint(&paint, host);
        assert_eq!(local.popup_text_quads.len(), 1);
        let q = &local.popup_text_quads[0];
        assert_eq!(q.bounds, [-2., 7., 8., 14.]);
        assert_eq!(q.clip_rect, [1., 7., 6., 12.]);
        assert_eq!(q.uv_rect, glyph.uv_rect);
        assert_eq!(local.viewports[0].rect, rect([-1., -1., 80., 40.]));
        assert_eq!(local.viewport_clips[0].1, rect([2., 1., 65., 22.]));
    }
}

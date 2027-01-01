//! Hard-stencil pass encoding, soft-shadow light passes, and ring buffer uploads.

use super::freeform::FreeformPipelines;
use super::mrt::{DIRECTIONAL_STRIDE, color_attachments_with_basis};
use super::pipelines::{FreeformDraw, Pipelines, PointDraw};
use super::soft_shadow::SoftShadowResources;
use super::{
    LIGHTMAP_2D_PASS, LightMap2DEvent, LightMap2DEventKind, LightMap2DObserver, LightMap2DPassInfo,
    SoftPipelines,
};
use crate::GpuDevice;
use std::ops::Range;

#[allow(clippy::too_many_arguments)]
pub(super) fn encode_hard_pass(
    gpu: &GpuDevice,
    encoder: &mut wgpu::CommandEncoder,
    info: &LightMap2DPassInfo<'_>,
    stencil: &wgpu::TextureView,
    uniform_bg: &wgpu::BindGroup,
    points: Option<(&wgpu::Buffer, Range<u64>)>,
    triangles: Option<(&wgpu::Buffer, Range<u64>)>,
    freeforms: Option<(&wgpu::Buffer, Range<u64>)>,
    pipelines: &Pipelines,
    ff_pipelines: Option<&FreeformPipelines>,
    pt_draws: &[&PointDraw],
    ff_draws: &[&FreeformDraw],
    observer: &mut Option<&mut dyn LightMap2DObserver>,
) -> bool {
    let query = observer.as_deref_mut().and_then(|o| o.begin_pass(info))
        .map(|w| (w.query_set.clone(), w.beginning_of_pass_write_index, w.end_of_pass_write_index));
    let trace_draws = observer.as_ref().is_some_and(|o| o.captures_draw_events());
    let started = trace_draws.then(crate::time::Instant::now);
    let attachments = color_attachments_with_basis(info);
    let attachment_count = if info.directional_colors.is_some() { DIRECTIONAL_STRIDE as usize } else { 1 };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(LIGHTMAP_2D_PASS),
        color_attachments: &attachments[..attachment_count],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: stencil,
            depth_ops: None,
            stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
        }),
        timestamp_writes: query.as_ref().map(|(q, b, e)| wgpu::RenderPassTimestampWrites {
            query_set: q, beginning_of_pass_write_index: *b, end_of_pass_write_index: *e,
        }),
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let mut stopped = trace_draws && report(observer, started, LightMap2DEventKind::Clear, None, 0..0, 0..0);
    if !stopped && (!pt_draws.is_empty() || !ff_draws.is_empty()) {
        pass.set_bind_group(0, uniform_bg, &[]);
        let mut stencil_ref = 0;
        for d in pt_draws {
            let [x, y, w, h] = d.scissor;
            pass.set_scissor_rect(x, y, w, h);
            let has_shadow = !d.stencil_vertices.is_empty();
            if has_shadow {
                stencil_ref += 1;
                pass.set_stencil_reference(stencil_ref);
                let s = trace_draws.then(crate::time::Instant::now);
                pass.set_pipeline(&pipelines.stencil);
                let (tb, tr) = triangles.as_ref().unwrap();
                pass.set_vertex_buffer(0, tb.slice(tr.clone()));
                if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::ShadowStencil.label()); }
                pass.draw(d.stencil_vertices.clone(), 0..1);
                stopped = trace_draws && report(observer, s, LightMap2DEventKind::ShadowStencil, Some(d.point_index), d.stencil_vertices.clone(), 0..1);
                if stopped { break; }
            }
            let (pb, pr) = points.as_ref().unwrap();
            pass.set_vertex_buffer(0, pb.slice(pr.clone()));
            let p = if has_shadow { &pipelines.lit } else { &pipelines.unshadowed };
            for p in std::iter::once(p).chain(d.partial_shadow.then_some(&pipelines.shadowed)) {
                let s = trace_draws.then(crate::time::Instant::now);
                pass.set_pipeline(p);
                if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::Accumulate.label()); }
                let inst = d.instance..d.instance + 1;
                pass.draw(0..4, inst.clone());
                stopped = trace_draws && report(observer, s, LightMap2DEventKind::Accumulate, Some(d.point_index), 0..4, inst);
                if stopped { break; }
            }
            if stopped { break; }
        }
        if !stopped && let Some(ffp) = ff_pipelines && let Some((fb, fr)) = freeforms.as_ref() {
            for d in ff_draws {
                let [x, y, w, h] = d.scissor;
                pass.set_scissor_rect(x, y, w, h);
                let has_shadow = !d.stencil_vertices.is_empty();
                if has_shadow {
                    stencil_ref += 1;
                    pass.set_stencil_reference(stencil_ref);
                    let s = trace_draws.then(crate::time::Instant::now);
                    pass.set_pipeline(&pipelines.stencil);
                    let (tb, tr) = triangles.as_ref().unwrap();
                    pass.set_vertex_buffer(0, tb.slice(tr.clone()));
                    if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::ShadowStencil.label()); }
                    pass.draw(d.stencil_vertices.clone(), 0..1);
                    stopped = trace_draws && report(observer, s, LightMap2DEventKind::ShadowStencil, Some(d.light_index), d.stencil_vertices.clone(), 0..1);
                    if stopped { break; }
                }
                pass.set_vertex_buffer(0, fb.slice(fr.clone()));
                let p = if has_shadow { &ffp.lit } else { &ffp.unshadowed };
                for p in std::iter::once(p).chain(d.partial_shadow.then_some(&ffp.shadowed)) {
                    let s = trace_draws.then(crate::time::Instant::now);
                    pass.set_pipeline(p);
                    if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::Accumulate.label()); }
                    pass.draw(d.vertices.clone(), 0..1);
                    stopped = trace_draws && report(observer, s, LightMap2DEventKind::Accumulate, Some(d.light_index), d.vertices.clone(), 0..1);
                    if stopped { break; }
                }
                if stopped { break; }
            }
        }
    }
    drop(pass);
    if let Some(observer) = observer { observer.end_pass(gpu, encoder, info); }
    stopped
}

#[allow(clippy::too_many_arguments)]
pub(super) fn encode_soft_lights(
    gpu: &GpuDevice,
    encoder: &mut wgpu::CommandEncoder,
    sr: &mut SoftShadowResources,
    sp: &SoftPipelines,
    [width, height]: [u32; 2],
    stride: u32,
    directional: bool,
    info: &LightMap2DPassInfo<'_>,
    uniform_bg: &wgpu::BindGroup,
    soft_buf: &wgpu::Buffer,
    base_sv: u32,
    pt_range: Option<(&wgpu::Buffer, Range<u64>)>,
    ff_range: Option<(&wgpu::Buffer, Range<u64>)>,
    soft_pts: &[&PointDraw],
    soft_ffs: &[&FreeformDraw],
    observer: &mut Option<&mut dyn LightMap2DObserver>,
) -> bool {
    sr.ensure_target(gpu, width, height);
    let (mask_view, mask_bg) = sr.target_views();
    let trace_draws = observer.as_ref().is_some_and(|o| o.captures_draw_events());
    for d in soft_pts {
        let sv_range = (d.soft_vertices.start + base_sv)..(d.soft_vertices.end + base_sv);
        let mask_started = trace_draws.then(crate::time::Instant::now);
        sr.encode_mask_pass(
            encoder, mask_view, uniform_bg, soft_buf, sv_range.clone(), d.scissor,
            trace_draws.then_some(LightMap2DEventKind::ShadowStencil.label()),
        );
        let mask_us = mask_started.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1_000_000.0);
        let query = observer.as_deref_mut().and_then(|o| o.begin_pass(info))
            .map(|w| (w.query_set.clone(), w.beginning_of_pass_write_index, w.end_of_pass_write_index));
        let attachments = color_attachments_with_basis(info);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(LIGHTMAP_2D_PASS),
            color_attachments: &attachments[..stride as usize],
            depth_stencil_attachment: None,
            timestamp_writes: query.as_ref().map(|(q, b, e)| wgpu::RenderPassTimestampWrites {
                query_set: q, beginning_of_pass_write_index: *b, end_of_pass_write_index: *e,
            }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let mut stopped = trace_draws && report_us(observer, mask_us, LightMap2DEventKind::ShadowStencil, Some(d.point_index), sv_range, 0..1);
        if !stopped {
            let (pb, pr) = pt_range.as_ref().unwrap();
            let [x, y, w, h] = d.scissor;
            let s = trace_draws.then(crate::time::Instant::now);
            pass.set_scissor_rect(x, y, w, h);
            pass.set_pipeline(if directional { &sp.point_dir } else { &sp.point_flat });
            pass.set_bind_group(0, uniform_bg, &[]);
            pass.set_bind_group(1, mask_bg, &[]);
            pass.set_vertex_buffer(0, pb.slice(pr.clone()));
            if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::Accumulate.label()); }
            let inst = d.instance..d.instance + 1;
            pass.draw(0..4, inst.clone());
            stopped = trace_draws && report(observer, s, LightMap2DEventKind::Accumulate, Some(d.point_index), 0..4, inst);
        }
        drop(pass);
        if let Some(observer) = observer { observer.end_pass(gpu, encoder, info); }
        if stopped { return true; }
    }
    for d in soft_ffs {
        let sv_range = (d.soft_vertices.start + base_sv)..(d.soft_vertices.end + base_sv);
        let mask_started = trace_draws.then(crate::time::Instant::now);
        sr.encode_mask_pass(
            encoder, mask_view, uniform_bg, soft_buf, sv_range.clone(), d.scissor,
            trace_draws.then_some(LightMap2DEventKind::ShadowStencil.label()),
        );
        let mask_us = mask_started.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1_000_000.0);
        let query = observer.as_deref_mut().and_then(|o| o.begin_pass(info))
            .map(|w| (w.query_set.clone(), w.beginning_of_pass_write_index, w.end_of_pass_write_index));
        let attachments = color_attachments_with_basis(info);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(LIGHTMAP_2D_PASS),
            color_attachments: &attachments[..stride as usize],
            depth_stencil_attachment: None,
            timestamp_writes: query.as_ref().map(|(q, b, e)| wgpu::RenderPassTimestampWrites {
                query_set: q, beginning_of_pass_write_index: *b, end_of_pass_write_index: *e,
            }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let mut stopped = trace_draws && report_us(observer, mask_us, LightMap2DEventKind::ShadowStencil, Some(d.light_index), sv_range, 0..1);
        if !stopped {
            let (fb, fr) = ff_range.as_ref().unwrap();
            let [x, y, w, h] = d.scissor;
            let s = trace_draws.then(crate::time::Instant::now);
            pass.set_scissor_rect(x, y, w, h);
            pass.set_pipeline(if directional { &sp.freeform_dir } else { &sp.freeform_flat });
            pass.set_bind_group(0, uniform_bg, &[]);
            pass.set_bind_group(1, mask_bg, &[]);
            pass.set_vertex_buffer(0, fb.slice(fr.clone()));
            if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::Accumulate.label()); }
            pass.draw(d.vertices.clone(), 0..1);
            stopped = trace_draws && report(observer, s, LightMap2DEventKind::Accumulate, Some(d.light_index), d.vertices.clone(), 0..1);
        }
        drop(pass);
        if let Some(observer) = observer { observer.end_pass(gpu, encoder, info); }
        if stopped { return true; }
    }
    false
}

pub(super) fn upload_ring_buffer<'a>(gpu: &GpuDevice, slot: &'a mut Option<wgpu::Buffer>, label: &str, bytes: &[u8]) -> Option<&'a wgpu::Buffer> {
    if bytes.is_empty() { return None; }
    let needed = bytes.len() as u64;
    if slot.as_ref().is_none_or(|buf| buf.size() < needed) {
        *slot = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: needed.max(256).next_power_of_two(),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    let buf = slot.as_ref().unwrap();
    gpu.queue.write_buffer(buf, 0, bytes);
    Some(buf)
}

fn report(
    observer: &mut Option<&mut dyn LightMap2DObserver>,
    started: Option<crate::time::Instant>,
    kind: LightMap2DEventKind,
    point_index: Option<usize>,
    vertices: Range<u32>,
    instances: Range<u32>,
) -> bool {
    report_us(observer, started.unwrap().elapsed().as_secs_f64() * 1_000_000.0, kind, point_index, vertices, instances)
}

fn report_us(
    observer: &mut Option<&mut dyn LightMap2DObserver>,
    cpu_encode_us: f64,
    kind: LightMap2DEventKind,
    point_index: Option<usize>,
    vertices: Range<u32>,
    instances: Range<u32>,
) -> bool {
    observer.as_deref_mut().is_some_and(|o| o.event(LightMap2DEvent {
        kind, point_index, vertices, instances, cpu_encode_us,
    }))
}

use super::{Replay, Step, named};
use crate::{CanvasFrame, CanvasNode, CanvasRuntime, canvas_projection::bounds};
use me_base::Vec2;
use me_ecs::{ParentEntity, World};
use me_gpu::{CanvasSoftClip, GpuDevice};
use me_render::{SceneRenderer, frame_debugger::{CANVAS_STENCIL_PALETTE, FrozenFrameSession, InspectAttachmentKind, PreviewOptions}};
use me_scene::{CanvasRenderMode, RectMask2D};
use me_ui::rect_layout::CanvasRect;
use serde_json::{Value, json};
use std::path::Path;

pub fn read_stencil(session: &mut FrozenFrameSession, renderer: &mut SceneRenderer, gpu: &GpuDevice, mask_bits: u64, size: [u32; 2]) -> Result<Vec<u8>, String> {
    let report = session.report();
    if report.target_size != size { return Err("stencil target size differs from color capture".into()); }
    let event = report.events.iter().rev().find(|event| event.stage_tag == "canvas_mask_push"
        && event.quad_sources.iter().any(|source| source.entity_bits == mask_bits)).ok_or("no stencil push for fixture template")?;
    let step = event.event_id as usize;
    let depth = usize::from(event.state.stencil_reference.ok_or("fixture stencil push has no reference")?) + 1;
    let rgba = |color: u32| { let [_, r, g, b] = color.to_be_bytes(); [r, g, b, 255] };
    let passed = rgba(*CANVAS_STENCIL_PALETTE.get(depth).ok_or("fixture stencil depth exceeds preview palette")?);
    session.replay(gpu, renderer, None, step, PreviewOptions { attachment: InspectAttachmentKind::Stencil, ..Default::default() }).map_err(|err| err.to_string())?;
    if session.preview().attachment() != Some(InspectAttachmentKind::Stencil) { return Err("frame replay did not publish stencil".into()); }
    let mut pixels = session.preview().read_rgba8(gpu).map_err(|err| err.to_string())?;
    check_size(size, &pixels)?;
    for pixel in pixels.chunks_exact_mut(4) {
        if !CANVAS_STENCIL_PALETTE.iter().any(|&color| pixel == rgba(color)) { return Err("unexpected pixel in stencil readback".into()); }
        let value = if pixel == passed { 255 } else { 0 };
        pixel.copy_from_slice(&[value, value, value, 255]);
    }
    Ok(pixels)
}

fn check_size([width, height]: [u32; 2], rgba: &[u8]) -> Result<(), String> {
    if width == 0 || height == 0 || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(format!("invalid {width}x{height} RGBA readback of {} bytes", rgba.len()));
    }
    Ok(())
}

fn sample_rgba(rgba: &[u8], size: [u32; 2], xy: [u32; 2]) -> Result<[u8; 4], String> {
    if xy[0] >= size[0] || xy[1] >= size[1] { return Err(format!("sample {xy:?} is outside {size:?}")); }
    let index = (xy[1] as usize * size[0] as usize + xy[0] as usize) * 4;
    Ok(rgba[index..index + 4].try_into().map_err(|_| "invalid RGBA pixel size")?)
}

pub struct Evidence {
    pub row: Value,
    pub cpu_plane: Option<Vec<u8>>,
}

fn mask_chain(world: &World, frame: &CanvasFrame, node: &CanvasNode) -> Result<Vec<(CanvasRect, [f32; 2])>, String> {
    let mut masks = Vec::new();
    let mut ancestor = world.get::<ParentEntity>(node.entity);
    while let Some(parent) = ancestor {
        if let Some(mask) = world.get::<RectMask2D>(parent.0).filter(|mask| mask.enabled) {
            let clip = frame.own_rect_clip(parent.0).ok_or("enabled fixture RectMask2D has no production clip")?;
            let rect = clip.rect;
            let softness = CanvasSoftClip::new(rect.min, rect.max, mask.softness).map_or([0.0; 2], |fade| {
                let [_, [x, y, ..]] = fade.shader_rows();
                [x, y]
            });
            masks.push((rect, softness));
        }
        if parent.0 == node.canvas { break; }
        ancestor = world.get::<ParentEntity>(parent.0);
    }
    masks.reverse();
    Ok(masks)
}

impl Replay {
    pub fn sample(&self, world: &World, step: &Step, host: &str, size: [u32; 2], rgba: &[u8], stencil: Option<&[u8]>, input: Vec<Value>, png: &Path) -> Result<Evidence, String> {
        check_size(size, rgba)?;
        let runtime = world.resource::<CanvasRuntime>();
        let frame = runtime.frame();
        let viewport = frame.view().ok_or("no production Canvas viewport")?.viewport;
        if !viewport.is_valid() || viewport.target_size != size { return Err(format!("Canvas target {:?} differs from {size:?} capture", viewport.target_size)); }
        let node = frame.node(self.child).ok_or("no production Canvas node for fixture child")?;
        let root = frame.root(node.canvas).ok_or("no production Canvas projection for fixture child")?;
        let matrix = frame.plane_to_clip(node.canvas).ok_or("no Canvas plane-to-clip matrix")?;
        let perspective = matrix.x_axis.w.abs().max(matrix.y_axis.w.abs()) > f32::EPSILON;
        let mode = match root.mode {
            CanvasRenderMode::ScreenSpaceOverlay => "overlay",
            CanvasRenderMode::ScreenSpaceCamera => "camera",
            CanvasRenderMode::WorldSpace if perspective => "world-perspective",
            CanvasRenderMode::WorldSpace => "world",
        };
        let origin = root.projection.unproject(Vec2::ZERO).ok_or("cannot unproject target origin")?.0;
        let canonical = |[x, y]: [f32; 2]| if perspective { [x, y] } else { [x - origin.x, origin.y - y] };
        let masks = mask_chain(world, frame, node)?;
        let clip_rect = |rect: CanvasRect| {
            let a = canonical(rect.min);
            let b = canonical(rect.max);
            [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
        };
        let target_box = |rect: CanvasRect| {
            let projected = bounds(rect, |point| root.projection.project(point)).ok_or("cannot project effective clip rectangle")?;
            Ok::<_, String>([projected.x, projected.y, projected.x + projected.width, projected.y + projected.height])
        };
        let target_clips = masks.iter().map(|(rect, _)| target_box(*rect)).collect::<Result<Vec<_>, _>>()?;
        let clips: Vec<_> = masks.iter().map(|(rect, softness)| json!({"rect": clip_rect(*rect), "softness": softness})).collect();
        let mut points = Vec::with_capacity(step.samples.len());
        let mut samples = Vec::with_capacity(step.samples.len());
        let stencil = if let Some(stencil) = stencil { check_size(size, stencil)?; Some(stencil) } else { None };
        for &xy in &step.samples {
            let target = xy.map(|axis| axis as f32 + 0.5);
            let window = viewport.target_to_window(target).ok_or("cannot map target pixel center")?;
            let p = frame.window_to_local(self.child, window).ok_or("cannot unproject target pixel center")?.plane;
            points.push(canonical(p));
            let overrides = step.sample_nodes.iter().find(|(at, _)| *at == xy).map(|(_, name)| {
                let entity = named(world, name)?;
                let alternate = frame.node(entity).filter(|other| other.canvas == node.canvas).ok_or("sample node must be in the fixture child's Canvas")?;
                Ok::<_, String>((alternate, mask_chain(world, frame, alternate)?))
            }).transpose()?;
            let (subject, chain) = overrides.as_ref().map_or((node, masks.as_slice()), |(alternate, clips)| (*alternate, clips.as_slice()));
            let mut coverage = if frame.clips().contains(subject.clip_chain, p.into()) { 1.0 } else { 0.0 };
            for (rect, softness) in chain {
                for axis in 0..2 {
                    let d = (p[axis] - rect.min[axis]).min(rect.max[axis] - p[axis]);
                    if softness[axis] > 0.0 { coverage *= (d / softness[axis]).clamp(0.0, 1.0); }
                }
            }
            let mut sample = json!({"xy": xy, "rgba": sample_rgba(rgba, size, xy)?, "coverage": coverage});
            if step.template_samples.contains(&xy) {
                let mask = self.template.ok_or("missing fixture template entity")?;
                let point = frame.window_to_local(mask, window).ok_or("cannot unproject template sample")?;
                let seen = frame.image_mask_sampler().observe(mask, point).ok_or("template asset missing in production Canvas frame")?;
                let stencil_pass = sample_rgba(stencil.ok_or("missing stencil readback")?, size, xy)?[0] == 255;
                let cpu_hit = frame.hit_test_detail(window).is_some_and(|hit| hit.button == Some(self.child));
                sample["template"] = json!({"alpha": seen.sample.map_or(0.0, |sample| sample.alpha), "cutoff": seen.cutoff,
                    "stencil_pass": stencil_pass, "cpu_hit": cpu_hit});
                sample["template_texel"] = json!(seen.sample.map(|sample| json!({"xy": sample.texel, "alpha_u8": sample.texel_alpha})));
                sample["effective_coverage"] = json!(if subject.entity == self.child && !stencil_pass { 0.0 } else { coverage });
            }
            samples.push(sample);
        }
        let slot = viewport.window_slot;
        let click_targets: Vec<_> = input.iter().filter_map(|event| event["button_click"]["entity"]["name"].as_str()).collect();
        let mut row = json!({"id": step.id, "host": host, "size": size, "png": png, "samples": samples,
            "viewport": {"window_slot": [slot.x, slot.y, slot.width, slot.height], "target_size": size, "dpi_scale": viewport.dpi_scale},
            "clips": clips, "target_clips": target_clips, "projection": {"mode": mode, "canvas_points": points},
            "plane_to_clip": matrix.to_cols_array(), "events": self.events, "counts": self.counts(runtime), "click_targets": click_targets, "routed_input": input});
        if let Some(scroll) = self.scroll {
            let status = runtime.scroll_status(world, scroll).ok_or("missing production ScrollRect status")?;
            let viewport_node = frame.node(status.viewport).ok_or("missing production ScrollRect viewport node")?;
            let rect = viewport_node.target_rect;
            row["scroll"] = json!({"offset_y": status.offset[1], "normalized_y": status.normalized_position[1],
                "viewport": [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height]});
        }
        if let Some(archive) = &self.archive { row["archive"] = archive.clone(); }
        let cpu_plane = stencil.map(|_| {
            let terminal = self.template.ok_or("stencil requested without fixture template")?;
            let mask = frame.node(terminal).ok_or("missing production template node")?;
            let sampler = frame.image_mask_sampler();
            let mut pixels = Vec::with_capacity(rgba.len());
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let window = viewport.target_to_window([x as f32 + 0.5, y as f32 + 0.5]).ok_or("cannot map template pixel")?;
                    let point = frame.window_to_local(terminal, window).ok_or("cannot unproject template pixel")?;
                    let pass = frame.before_own_image_mask(mask, point) && sampler.observe(terminal, point).is_some_and(|sample| sample.passes);
                    let value = if pass { 255 } else { 0 };
                    pixels.extend_from_slice(&[value, value, value, 255]);
                }
            }
            Ok::<_, String>(pixels)
        }).transpose()?;
        Ok(Evidence { row, cpu_plane })
    }
}

impl Step {
    pub fn needs_stencil(&self) -> bool { !self.template_samples.is_empty() }
}

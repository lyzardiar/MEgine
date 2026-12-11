use super::{CaptureRun, DebugAttachment, DebugPass, EditorOverlayRenderer, FrozenFrameSession, GpuDevice, PassGroupRecord, SceneRenderer, wgpu};
use me_gpu::GraphResourceId;
use serde::Serialize;
use std::{collections::HashMap, sync::{atomic::{AtomicU64, Ordering}, mpsc}};

#[path = "pixel_history_tests.rs"]
mod fixtures;
pub use fixtures::verify_pixel_history_fixtures;

pub const PIXEL_HISTORY_LIMIT: usize = 128;
const SLOT_BYTES: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
const AUXILIARY_TARGET: u32 = 1 << 31;

pub(super) fn next_capture_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PixelHistoryTarget {
    pub id: u32,
    pub name: String,
    pub size: [u32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PixelHistoryQuery {
    pub capture_id: u64,
    pub request_id: u64,
    pub target_id: u32,
    pub pixel: [u32; 2],
    pub source_size: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum PixelHistoryValue {
    Unorm { rgba: [u8; 4], linear: [f32; 4], srgb: bool },
    Float16 { bits: [u16; 4], linear: [f32; 4] },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum PixelHistoryStatus {
    Value(PixelHistoryValue),
    InvalidAttachment,
    Discarded,
    UndefinedContents,
    UnresolvedMsaa,
    UnsupportedFormat,
    ReadbackUnavailable,
    BudgetExceeded,
    ReadbackFailed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PixelHistoryRow {
    pub submit_index: u32,
    pub pass_index: u32,
    pub pass_name: String,
    pub last_event: Option<u32>,
    pub size: [u32; 2],
    pub format: String,
    pub pixel: Option<[u32; 2]>,
    pub status: PixelHistoryStatus,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct PixelHistoryStats {
    pub replays: u32,
    pub copies: u32,
    pub readback_bytes: u32,
    pub maps: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PixelHistoryResult {
    pub query: PixelHistoryQuery,
    pub rows: Vec<PixelHistoryRow>,
    pub stats: PixelHistoryStats,
}

/// Maps one source texel center to the corresponding destination texel without rounding or overflow.
pub fn remap_pixel_history_texel(pixel: [u32; 2], source_size: [u32; 2], size: [u32; 2]) -> Option<[u32; 2]> {
    if size.contains(&0) || pixel[0] >= source_size[0] || pixel[1] >= source_size[1] { return None; }
    Some(std::array::from_fn(|i| {
        let odd_center = 2 * u128::from(pixel[i]) + 1;
        (odd_center * u128::from(size[i]) / (2 * u128::from(source_size[i]))) as u32
    }))
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum TargetKey {
    Graph(u32, GraphResourceId, Subresource),
    External(wgpu::Texture, Option<usize>, Subresource),
    Renderer(u32, Subresource),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Subresource {
    mip: u32,
    layer: u32,
}

#[derive(Default)]
pub(super) struct OutputTracker {
    targets: HashMap<TargetKey, u32>,
    storage: HashMap<(wgpu::Texture, Subresource), (u32, bool)>,
    pub(super) camera_scope: Option<usize>,
}

pub(super) struct CapturedColor {
    id: u32,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    subresource: Subresource,
    defined: bool,
    status: Option<PixelHistoryStatus>,
}

pub(super) type ObservedColors<'a> = [Option<(CapturedColor, &'a wgpu::Texture)>; 2];

impl OutputTracker {
    pub(super) fn observe<'a>(&mut self, submit: u32, pass: &DebugPass<'a>, shared_color: Option<&wgpu::Texture>) -> ObservedColors<'a> {
        let source = pass.color_resolve_source.as_ref().and_then(|color| {
            self.output(submit, pass, color, shared_color, false, None)
        });
        let resolved = pass.color_resolve_source.as_ref().map(|attachment| {
            source.as_ref().map_or_else(|| pass.color_full_write || matches!(attachment.ops.load, wgpu::LoadOp::Clear(_)), |(color, _)| color.defined)
        });
        let primary = pass.color.as_ref().and_then(|color| self.output(submit, pass, color, shared_color, true, resolved));
        [primary, source]
    }

    fn output<'a>(&mut self, submit: u32, pass: &DebugPass<'a>, color: &DebugAttachment<'a, wgpu::Color>, shared_color: Option<&wgpu::Texture>,
        primary: bool, resolved: Option<bool>) -> Option<(CapturedColor, &'a wgpu::Texture)> {
        let view = color.view;
        let texture = view.texture();
        // An attachment with multiple subresources must state which mip and layer were written.
        let layer = color.array_layer.or_else(|| (texture.depth_or_array_layers() == 1).then_some(0))?;
        let mip = color.mip_level.or_else(|| (texture.mip_level_count() == 1).then_some(0))?;
        if texture.dimension() != wgpu::TextureDimension::D2 { return None; }
        let subresource = Subresource { mip, layer };
        let storage = (texture.clone(), subresource);
        let key = if let Some(id) = pass.color_logical_id.filter(|_| primary) {
            TargetKey::Renderer(id, subresource)
        } else if let Some(graph) = pass.graph {
            let Some(resource) = pass.color_graph_id.filter(|_| primary).and_then(|id| graph.resource(id)) else {
                self.storage.remove(&storage);
                return None;
            };
            if resource.external && (pass.color_link_external || shared_color == Some(texture)) { TargetKey::External(texture.clone(), None, subresource) }
            else { TargetKey::Graph(submit, resource.id, subresource) }
        } else {
            let camera = self.camera_scope.filter(|_| pass.color_camera_local);
            TargetKey::External(texture.clone(), camera, subresource)
        };
        let next_id = self.targets.len() as u32;
        let id = *self.targets.entry(key).or_insert(next_id);
        let contents = self.storage.entry(storage).or_insert((id, false));
        let size = color.size();
        let format = color.format();
        let valid = !size.contains(&0) && layer < texture.depth_or_array_layers();
        let fully_defined = resolved.unwrap_or_else(|| pass.color_full_write || matches!(color.ops.load, wgpu::LoadOp::Clear(_))
            || *contents == (id, true));
        let stored = color.ops.store == wgpu::StoreOp::Store;
        *contents = (id, valid && stored && fully_defined);
        let status = if !valid { Some(PixelHistoryStatus::InvalidAttachment) }
            else if !stored { Some(PixelHistoryStatus::Discarded) }
            else if !fully_defined { Some(PixelHistoryStatus::UndefinedContents) }
            else if texture.sample_count() != 1 { Some(PixelHistoryStatus::UnresolvedMsaa) }
            else if !supported(format) { Some(PixelHistoryStatus::UnsupportedFormat) }
            else if !texture.usage().contains(wgpu::TextureUsages::COPY_SRC) { Some(PixelHistoryStatus::ReadbackUnavailable) }
            else { None };
        Some((CapturedColor { id, size, format, subresource, defined: valid && fully_defined, status }, texture))
    }
}

#[derive(Default)]
pub(super) struct PixelHistoryCapture {
    tracker: OutputTracker,
    passes: Vec<[Option<CapturedColor>; 2]>,
    scene_passes: usize,
}

impl PixelHistoryCapture {
    pub(super) fn set_camera_scope(&mut self, camera: Option<usize>) { self.tracker.camera_scope = camera; }

    pub(super) fn record(&mut self, submit: u32, pass: &DebugPass<'_>, shared_color: Option<&wgpu::Texture>) {
        self.record_preview(submit, pass, shared_color);
        self.scene_passes = self.passes.len();
    }

    pub(super) fn record_preview(&mut self, submit: u32, pass: &DebugPass<'_>, shared_color: Option<&wgpu::Texture>) {
        self.passes.push(self.tracker.observe(submit, pass, shared_color).map(|entry| entry.map(|(color, _)| color)));
    }

    // The frozen inputs or renderer own the textures. Retain only capture-local metadata here.
    pub(super) fn seal(&mut self) { self.tracker = OutputTracker::default(); }
}

struct PlannedCopy {
    pass: u32,
    row: usize,
    color: (u32, wgpu::TextureFormat, Subresource),
    written: bool,
}

pub(super) struct PixelBatch {
    result: PixelHistoryResult,
    plans: Vec<PlannedCopy>,
    buffer: Option<wgpu::Buffer>,
    next: usize,
}

impl PixelBatch {
    fn new<'a>(gpu: &GpuDevice, query: PixelHistoryQuery, outputs: impl IntoIterator<Item = (u32, &'a PassGroupRecord, &'a CapturedColor)>) -> Self {
        let mut rows = Vec::new();
        let mut plans = Vec::new();
        for (pass, group, color) in outputs {
            let pixel = remap_pixel_history_texel(query.pixel, query.source_size, color.size);
            let status = if let Some(status) = color.status.clone() { status }
                else if pixel.is_none() { PixelHistoryStatus::InvalidAttachment }
                else if plans.len() == PIXEL_HISTORY_LIMIT { PixelHistoryStatus::BudgetExceeded }
                else {
                    plans.push(PlannedCopy { pass, row: rows.len(), color: (color.id, color.format, color.subresource), written: false });
                    PixelHistoryStatus::ReadbackFailed
                };
            let (start, end) = group.event_range;
            rows.push(PixelHistoryRow { submit_index: group.submit_index, pass_index: group.pass_index, pass_name: group.pass_label.clone(),
                last_event: (start < end).then(|| end - 1), size: color.size, format: format!("{:?}", color.format), pixel, status });
        }
        let readback_bytes = plans.len() as u32 * SLOT_BYTES;
        let buffer = (readback_bytes != 0).then(|| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Frame Debugger pixel history readback"), size: u64::from(readback_bytes),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
        }));
        let stats = PixelHistoryStats { replays: u32::from(buffer.is_some()), readback_bytes, ..Default::default() };
        Self { result: PixelHistoryResult { query, rows, stats }, plans, buffer, next: 0 }
    }

    pub(super) fn copy(&mut self, encoder: &mut wgpu::CommandEncoder, pass: u32, outputs: &ObservedColors<'_>) {
        let Some(plan) = self.plans.get_mut(self.next).filter(|plan| plan.pass == pass) else { return; };
        let slot = self.next as u64;
        self.next += 1;
        let row = &self.result.rows[plan.row];
        let Some((color, texture)) = outputs.iter().flatten().find(|(color, _)| {
            (color.id, color.format, color.subresource) == plan.color && color.size == row.size && color.status.is_none()
        }) else { return; };
        let [x, y] = row.pixel.expect("planned copy has valid coordinates");
        encoder.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo {
            texture, mip_level: color.subresource.mip, origin: wgpu::Origin3d { x, y, z: color.subresource.layer }, aspect: wgpu::TextureAspect::All,
        }, wgpu::TexelCopyBufferInfo {
            buffer: self.buffer.as_ref().expect("planned copy has a buffer"),
            layout: wgpu::TexelCopyBufferLayout { offset: slot * u64::from(SLOT_BYTES), bytes_per_row: Some(SLOT_BYTES), rows_per_image: Some(1) },
        }, wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 });
        plan.written = true;
        self.result.stats.copies += 1;
    }

    fn map(mut self) -> PixelHistoryReadback {
        let ready = (self.result.stats.copies != 0).then(|| {
            let (tx, rx) = mpsc::channel();
            self.buffer.as_ref().expect("copies have a buffer").slice(..).map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result.is_ok());
            });
            self.result.stats.maps = 1;
            rx
        });
        PixelHistoryReadback { batch: Some(self), ready }
    }

    fn finish(mut self, mapped: bool) -> PixelHistoryResult {
        if mapped {
            let buffer = self.buffer.as_ref().expect("mapping has a buffer");
            if let Ok(data) = buffer.slice(..).get_mapped_range() {
                for (slot, copy) in self.plans.iter().enumerate().filter(|(_, copy)| copy.written) {
                    let start = slot * SLOT_BYTES as usize;
                    let value = decode(copy.color.1, &data[start..start + 8]);
                    self.result.rows[copy.row].status = PixelHistoryStatus::Value(value);
                }
            }
            buffer.unmap();
        }
        self.result
    }
}

pub struct PixelHistoryReadback {
    batch: Option<PixelBatch>,
    ready: Option<mpsc::Receiver<bool>>,
}

impl PixelHistoryReadback {
    pub fn poll(&mut self, gpu: &GpuDevice) -> Option<PixelHistoryResult> {
        self.batch.as_ref()?;
        let mapped = match &self.ready {
            Some(ready) => {
                let poll = gpu.device.poll(wgpu::PollType::Poll);
                match ready.try_recv() {
                    Ok(mapped) => mapped,
                    Err(mpsc::TryRecvError::Empty) if poll.is_ok() => return None,
                    Err(_) => false,
                }
            }
            None => false,
        };
        self.batch.take().map(|batch| batch.finish(mapped))
    }
}

impl FrozenFrameSession {
    pub fn capture_id(&self) -> u64 { self.capture_id }

    pub fn pixel_history_target(&self, step: usize) -> Option<PixelHistoryTarget> {
        let event = self.report.events.get(step)?;
        let pass = self.report.passes.get(event.pass_index as usize)?;
        let color = pass.color_target.as_ref().filter(|color| color.inspectable)?;
        let offset = self.pixel_history_pass_offset();
        let (session, index, tag) = if (event.pass_index as usize) < offset {
            (self.auxiliary.as_deref()?, event.pass_index as usize, AUXILIARY_TARGET)
        } else { (self, event.pass_index as usize - offset, 0) };
        let captured = session.pixel_history.passes.get(index)?.first()?.as_ref()?;
        Some(PixelHistoryTarget { id: captured.id | tag, name: color.name.clone(), size: captured.size })
    }

    pub fn read_pixel_history(&self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: Option<&EditorOverlayRenderer>, query: PixelHistoryQuery)
        -> Result<PixelHistoryReadback, String> {
        if query.capture_id != self.capture_id || !self.resources_valid(renderer) || gpu.device != renderer.gpu.device {
            return Err("Frame Debugger pixel history capture is stale".into());
        }
        if remap_pixel_history_texel(query.pixel, query.source_size, query.source_size).is_none() {
            return Err("Frame Debugger pixel history coordinate is invalid".into());
        }
        let (session, offset) = if query.target_id & AUXILIARY_TARGET != 0 {
            (self.auxiliary.as_deref().ok_or("Frame Debugger auxiliary capture is unavailable")?, 0)
        } else { (self, self.pixel_history_pass_offset()) };
        if !session.resources_valid(renderer) { return Err("Frame Debugger pixel history resources changed".into()); }
        let target = query.target_id & !AUXILIARY_TARGET;
        let outputs = session.pixel_history.passes.iter().take(session.pixel_history.scene_passes).enumerate().filter_map(|(index, attachments)| {
            let color = attachments.iter().flatten().find(|color| color.id == target)?;
            Some((index as u32, self.report.passes.get(offset + index)?, color))
        });
        let mut batch = PixelBatch::new(gpu, query, outputs);
        if batch.buffer.is_some() { session.inputs.encode(renderer, overlay, CaptureRun::History { batch: &mut batch }); }
        Ok(batch.map())
    }

    fn pixel_history_pass_offset(&self) -> usize {
        self.auxiliary.as_ref().map_or(0, |auxiliary| auxiliary.report.passes.len())
    }
}

fn supported(format: wgpu::TextureFormat) -> bool {
    use wgpu::TextureFormat::*;
    matches!(format, Rgba8Unorm | Bgra8Unorm | Rgba8UnormSrgb | Bgra8UnormSrgb | Rgba16Float)
}

fn decode(format: wgpu::TextureFormat, data: &[u8]) -> PixelHistoryValue {
    use wgpu::TextureFormat::*;
    if format == Rgba16Float {
        let bits = std::array::from_fn(|i| u16::from_le_bytes([data[2 * i], data[2 * i + 1]]));
        return PixelHistoryValue::Float16 { bits, linear: bits.map(half_to_f32) };
    }
    let mut rgba: [u8; 4] = data[..4].try_into().expect("four color bytes");
    if matches!(format, Bgra8Unorm | Bgra8UnormSrgb) { rgba.swap(0, 2); }
    let srgb = matches!(format, Rgba8UnormSrgb | Bgra8UnormSrgb);
    let linear = std::array::from_fn(|i| {
        let code = f32::from(rgba[i]) / 255.0;
        if !srgb || i == 3 { code }
        else if code <= 0.04045 { code / 12.92 }
        else { ((code + 0.055) / 1.055).powf(2.4) }
    });
    PixelHistoryValue::Unorm { rgba, linear, srgb }
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = u32::from(bits >> 10 & 0x1f);
    let mantissa = u32::from(bits & 0x03ff);
    match exponent {
        0 => f32::from_bits(sign) + f32::from_bits(sign | ((127 - 24) << 23)) * mantissa as f32,
        31 => f32::from_bits(sign | 0x7f80_0000 | mantissa << 13),
        _ => f32::from_bits(sign | (exponent + 112) << 23 | mantissa << 13),
    }
}

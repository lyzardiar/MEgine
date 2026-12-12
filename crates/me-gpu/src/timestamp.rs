use crate::{GpuDevice, GpuError};
use std::sync::{mpsc, Arc};

#[path = "timestamp_ring.rs"]
mod ring;
pub use ring::{GpuTimestampRing, GpuTimestampRingCounters, RawGpuTimestamps, LIVE_RING_SLOTS};

pub const MAX_TIMESTAMP_PASSES: u32 = 128;
const QUERIES_PER_PASS: u32 = 2;
const BYTES_PER_PASS: u64 = QUERIES_PER_PASS as u64 * size_of::<u64>() as u64;
const RESOLVE_ALIGNMENT: u64 = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;
const RESOLVE_BYTES: u64 = MAX_TIMESTAMP_PASSES as u64 * RESOLVE_ALIGNMENT;
const BUFFER_BYTES: u64 = MAX_TIMESTAMP_PASSES as u64 * BYTES_PER_PASS;

/// Allocated only while a supported device is capturing a frame.
pub struct GpuTimestampCollector {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readbacks: [Arc<wgpu::Buffer>; 2],
    next_slot: usize,
    period_ns: f32,
}

impl GpuTimestampCollector {
    pub fn new(gpu: &GpuDevice) -> Option<Self> {
        if gpu.caps.timestamp_query_disabled_by_config || !gpu.caps.supports_timestamp_query {
            return None;
        }
        let buffer = |label, size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label), size, usage, mapped_at_creation: false,
        });
        Some(Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("me-frame-debug-timestamps"), ty: wgpu::QueryType::Timestamp,
                count: MAX_TIMESTAMP_PASSES * QUERIES_PER_PASS,
            }),
            resolve: buffer("me-frame-debug-timestamp-resolve", RESOLVE_BYTES, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readbacks: std::array::from_fn(|_| Arc::new(buffer("me-frame-debug-timestamp-readback", BUFFER_BYTES, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ))),
            next_slot: 0,
            period_ns: gpu.queue.get_timestamp_period(),
        })
    }

    /// Reserve one staging slot. Pending readbacks keep their slots unavailable until read or dropped.
    pub fn begin_frame(&mut self) -> Option<GpuTimestampFrame<'_>> {
        let index = [self.next_slot, 1 - self.next_slot].into_iter().find(|&i| Arc::strong_count(&self.readbacks[i]) == 1)?;
        self.next_slot = 1 - index;
        Some(GpuTimestampFrame {
            queries: &self.queries, resolve: &self.resolve, readback: self.readbacks[index].clone(),
            period_ns: self.period_ns, resolved_ends: Vec::new(),
        })
    }
}

pub struct GpuTimestampFrame<'a> {
    queries: &'a wgpu::QuerySet,
    resolve: &'a wgpu::Buffer,
    readback: Arc<wgpu::Buffer>,
    period_ns: f32,
    resolved_ends: Vec<u32>,
}

impl<'a> GpuTimestampFrame<'a> {
    /// Use the actual render pass's zero-based index across all submissions in the frame.
    pub fn pass_writes(&self, pass_index: u32) -> Option<wgpu::RenderPassTimestampWrites<'a>> {
        if pass_index >= MAX_TIMESTAMP_PASSES {
            return None;
        }
        let start = pass_index * QUERIES_PER_PASS;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: self.queries, beginning_of_pass_write_index: Some(start), end_of_pass_write_index: Some(start + 1),
        })
    }

    pub fn compute_pass_writes(&self, pass_index: u32) -> Option<wgpu::ComputePassTimestampWrites<'a>> {
        let writes = self.pass_writes(pass_index)?;
        Some(wgpu::ComputePassTimestampWrites { query_set: writes.query_set, beginning_of_pass_write_index: writes.beginning_of_pass_write_index,
            end_of_pass_write_index: writes.end_of_pass_write_index })
    }

    /// Resolve newly encoded passes before submitting this encoder. `pass_count` is cumulative.
    pub fn resolve_passes(&mut self, encoder: &mut wgpu::CommandEncoder, pass_count: u32) {
        let end = pass_count.min(MAX_TIMESTAMP_PASSES);
        let start = self.resolved_ends.last().copied().unwrap_or(0);
        if end <= start {
            return;
        }
        encoder.resolve_query_set(self.queries, start * QUERIES_PER_PASS..end * QUERIES_PER_PASS, self.resolve, u64::from(start) * RESOLVE_ALIGNMENT);
        self.resolved_ends.push(end);
    }

    /// Copy resolved segments to compact staging after all render encoders have been submitted.
    /// A separate submission orders these reads after the Vulkan query resolve writes.
    pub fn request_readback(self, gpu: &GpuDevice) -> Option<GpuTimestampReadback> {
        let bytes = u64::from(*self.resolved_ends.last()?) * BYTES_PER_PASS;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-frame-debug-timestamp-copy") });
        let mut start = 0;
        for end in self.resolved_ends {
            encoder.copy_buffer_to_buffer(self.resolve, u64::from(start) * RESOLVE_ALIGNMENT, &self.readback,
                u64::from(start) * BYTES_PER_PASS, u64::from(end - start) * BYTES_PER_PASS);
            start = end;
        }
        gpu.queue.submit(Some(encoder.finish()));
        let (tx, rx) = mpsc::channel();
        self.readback.slice(..bytes).map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        Some(GpuTimestampReadback { buffer: self.readback, rx, bytes, period_ns: self.period_ns, pending: true })
    }
}

pub struct GpuTimestampReadback {
    buffer: Arc<wgpu::Buffer>,
    rx: mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    bytes: u64,
    period_ns: f32,
    pending: bool,
}

impl GpuTimestampReadback {
    pub fn try_read(&mut self, gpu: &GpuDevice) -> Result<Option<Vec<f64>>, GpuError> {
        if !self.pending {
            return Ok(None);
        }
        gpu.device.poll(wgpu::PollType::Poll).map_err(readback_error)?;
        match self.rx.try_recv() {
            Ok(result) => self.read_mapped(result).map(Some),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(err) => Err(readback_error(err)),
        }
    }

    /// Wait on the originating device and return milliseconds in global pass index order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(mut self, gpu: &GpuDevice) -> Result<Vec<f64>, GpuError> {
        if !self.pending {
            return Err(GpuError::Readback("timestamp values already read".into()));
        }
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(readback_error)?;
        let result = self.rx.recv().map_err(readback_error)?;
        self.read_mapped(result)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn wait(mut self, gpu: &GpuDevice) -> Result<Vec<f64>, GpuError> {
        self.try_read(gpu)?.ok_or_else(|| GpuError::Readback("browser timestamps are still pending".into()))
    }

    fn read_mapped(&mut self, result: Result<(), wgpu::BufferAsyncError>) -> Result<Vec<f64>, GpuError> {
        result.map_err(readback_error)?;
        let mapped = self.buffer.slice(..self.bytes).get_mapped_range().map_err(readback_error)?;
        let (pairs, _) = mapped.as_chunks::<{ BYTES_PER_PASS as usize }>();
        let values = pairs.iter().map(|pair| {
            let (start, end) = pair.split_at(size_of::<u64>());
            let start = u64::from_ne_bytes(start.try_into().unwrap());
            let end = u64::from_ne_bytes(end.try_into().unwrap());
            end.wrapping_sub(start) as f64 * f64::from(self.period_ns) / 1_000_000.0
        }).collect();
        drop(mapped);
        self.buffer.unmap();
        self.pending = false;
        Ok(values)
    }
}

impl Drop for GpuTimestampReadback {
    fn drop(&mut self) {
        if self.pending {
            self.buffer.unmap();
        }
    }
}

fn readback_error(error: impl std::fmt::Debug) -> GpuError {
    GpuError::Readback(format!("frame timestamp query: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GpuDeviceConfig, OffscreenCaptureTarget};

    #[test]
    fn timestamp_collector_is_absent_when_disabled_or_unavailable() {
        let mut gpu = GpuDevice::new_headless(GpuDeviceConfig {
            disable_timestamp_query: true, ..Default::default()
        }).unwrap();
        assert!(gpu.caps.timestamp_query_disabled_by_config);
        assert!(!gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY));
        assert!(GpuTimestampCollector::new(&gpu).is_none());
        eprintln!("timestamp disable verified on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);

        // Exercise the missing-feature capabilities with a real device lacking TIMESTAMP_QUERY.
        Arc::get_mut(&mut gpu).unwrap().caps.timestamp_query_disabled_by_config = false;
        assert!(!gpu.caps.supports_timestamp_query);
        assert!(GpuTimestampCollector::new(&gpu).is_none());
    }

    #[test]
    fn timestamp_readback_spans_submits_and_keeps_pending_frames_separate() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let Some(mut collector) = GpuTimestampCollector::new(&gpu) else {
            eprintln!("timestamp query unavailable on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
            return;
        };
        // A clear-only pass may get identical start and end ticks. Submit actual
        // blended draws in each nonempty encoder, including the one-pass frame.
        let target = OffscreenCaptureTarget::new(&gpu, 256, 256);
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("timestamp-test"),
            source: wgpu::ShaderSource::Wgsl(r#"
                @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                    let xy = array(vec2f(-1,-1), vec2f(3,-1), vec2f(-1,3));
                    return vec4f(xy[i], 0, 1);
                }
                @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
                    return vec4f(p.xy / 256.0, 0.35, 0.25);
                }
            "#.into()),
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("timestamp-test"), layout: None,
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target.format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
            multiview_mask: None, cache: None,
        });
        let mut pending = Vec::new();
        for (first_submit, total_passes) in [(3, MAX_TIMESTAMP_PASSES + 2), (1, 1)] {
            let mut frame = collector.begin_frame().unwrap();
            for range in [0..first_submit, first_submit..total_passes] {
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                let pass_count = range.end;
                for index in range {
                    let writes = frame.pass_writes(index);
                    if index < MAX_TIMESTAMP_PASSES {
                        let writes = writes.as_ref().unwrap();
                        assert_eq!(writes.beginning_of_pass_write_index, Some(2 * index));
                        assert_eq!(writes.end_of_pass_write_index, Some(2 * index + 1));
                    } else {
                        assert!(writes.is_none());
                    }
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &target.view, depth_slice: None, resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                        })],
                        timestamp_writes: writes,
                        ..Default::default()
                    });
                    if index == 0 || index == first_submit {
                        pass.set_pipeline(&pipeline);
                        pass.draw(0..3, 0..16);
                    }
                }
                frame.resolve_passes(&mut encoder, pass_count);
                gpu.queue.submit(Some(encoder.finish()));
            }
            pending.push(frame.request_readback(&gpu).unwrap());
        }
        assert!(collector.begin_frame().is_none());
        for (readback, expected_count) in pending.into_iter().zip([MAX_TIMESTAMP_PASSES as usize, 1]) {
            let durations = readback.wait(&gpu).unwrap();
            assert_eq!(durations.len(), expected_count);
            eprintln!("read {expected_count} timestamps, first draw {:.6} ms", durations[0]);
            assert!(durations.iter().all(|ms| (0.0..1_000.0).contains(ms)), "invalid durations on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
            assert!(durations.iter().any(|&ms| ms > 0.0), "no timestamp progress on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
        }
        assert!(collector.begin_frame().is_some());
        eprintln!("timestamp readback verified on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
    }
}

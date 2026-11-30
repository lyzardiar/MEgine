use me_gpu::{wgpu, GpuDevice, GpuError, GpuTimestampCollector, GpuTimestampFrame, MAX_TIMESTAMP_PASSES};
use serde::{Deserialize, Serialize};

/// Timing availability for the capture device, independent of capture and replay state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GpuTimingMode {
    Hardware { timestamp_period_ns: f32 },
    Unsupported { reason: TimestampUnavailable },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimestampUnavailable {
    AdapterFeatureMissing,
    DisabledByFlag,
}

impl GpuTimingMode {
    pub fn from_gpu(gpu: &GpuDevice) -> Self {
        if gpu.caps.timestamp_query_disabled_by_config {
            Self::Unsupported { reason: TimestampUnavailable::DisabledByFlag }
        } else if gpu.caps.supports_timestamp_query {
            Self::Hardware { timestamp_period_ns: gpu.queue.get_timestamp_period() }
        } else {
            Self::Unsupported { reason: TimestampUnavailable::AdapterFeatureMissing }
        }
    }
}

/// Borrows the capture owner's collector across all submissions of one captured frame.
/// Event recording, CPU timing and replay use their own state.
pub(crate) struct PassTiming<'a> {
    mode: GpuTimingMode,
    frame: Option<GpuTimestampFrame<'a>>,
    pool_exhausted: bool,
}

impl<'a> PassTiming<'a> {
    /// The owner keeps the collector with the same device for the capture lifetime.
    /// Unsupported modes leave the optional collector slot untouched.
    pub(crate) fn begin(gpu: &GpuDevice, collector: &'a mut Option<GpuTimestampCollector>) -> Result<Self, GpuError> {
        let mode = GpuTimingMode::from_gpu(gpu);
        let frame = if matches!(mode, GpuTimingMode::Hardware { .. }) {
            if collector.is_none() {
                *collector = GpuTimestampCollector::new(gpu);
            }
            Some(collector.as_mut().and_then(GpuTimestampCollector::begin_frame)
                .ok_or_else(|| GpuError::Readback("no frame timestamp readback slot available".into()))?)
        } else {
            None
        };
        Ok(Self { mode, frame, pool_exhausted: false })
    }

    pub(crate) fn mode(&self) -> GpuTimingMode {
        self.mode
    }

    pub(crate) fn pool_exhausted(&self) -> bool {
        self.pool_exhausted
    }

    /// Call at actual render pass begin with the same global index used by the report.
    pub(crate) fn pass_writes(&mut self, pass_index: u32) -> Option<wgpu::RenderPassTimestampWrites<'a>> {
        let frame = self.frame.as_ref()?;
        if pass_index >= MAX_TIMESTAMP_PASSES && !self.pool_exhausted {
            tracing::warn!(pass_index, limit = MAX_TIMESTAMP_PASSES, "TimestampPoolExhausted");
            self.pool_exhausted = true;
        }
        frame.pass_writes(pass_index)
    }

    /// Call before each queue submit with the cumulative count of actual render passes encoded.
    pub(crate) fn resolve_passes(&mut self, encoder: &mut wgpu::CommandEncoder, pass_count: u32) {
        if let Some(frame) = self.frame.as_mut() {
            frame.resolve_passes(encoder, pass_count);
        }
    }

    /// Call once after the final submit, on the capture device. Readback errors are returned
    /// separately so the owner can report the failure and retain the already recorded events.
    pub(crate) fn finish(self, gpu: &GpuDevice) -> Result<PassDurations, GpuError> {
        let values_ms = match self.frame.and_then(|frame| frame.request_readback(gpu)) {
            Some(readback) => readback.wait(gpu)?,
            None => Vec::new(),
        };
        Ok(PassDurations { values_ms })
    }
}

pub(crate) struct PassDurations {
    values_ms: Vec<f64>,
}

impl PassDurations {
    pub(crate) fn gpu_time_ms(&self, pass_index: u32) -> Option<f64> {
        self.values_ms.get(pass_index as usize).copied()
    }

    pub(crate) fn total_gpu_time_ms(&self) -> Option<f64> {
        (!self.values_ms.is_empty()).then(|| self.values_ms.iter().sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
    use std::sync::Arc;

    #[test]
    fn timestamp_unsupported_has_no_pass_or_total_timings() {
        let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).unwrap();
        for reason in [TimestampUnavailable::DisabledByFlag, TimestampUnavailable::AdapterFeatureMissing] {
            Arc::get_mut(&mut gpu).unwrap().caps.timestamp_query_disabled_by_config = reason == TimestampUnavailable::DisabledByFlag;
            let mut collector = None;
            let mut timing = PassTiming::begin(&gpu, &mut collector).unwrap();
            assert_eq!(timing.mode(), GpuTimingMode::Unsupported { reason });
            assert!(timing.pass_writes(0).is_none());
            assert!(timing.pass_writes(MAX_TIMESTAMP_PASSES).is_none());
            assert!(!timing.pool_exhausted());
            let durations = timing.finish(&gpu).unwrap();
            assert_eq!(durations.gpu_time_ms(0), None);
            assert_eq!(durations.total_gpu_time_ms(), None);
            assert!(collector.is_none());
        }
    }

    #[test]
    fn timestamp_durations_keep_global_indices_across_submits_and_pool_exhaustion() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let GpuTimingMode::Hardware { timestamp_period_ns } = GpuTimingMode::from_gpu(&gpu) else { return; };
        let mut collector = None;
        let mut timing = PassTiming::begin(&gpu, &mut collector).unwrap();
        assert_eq!(timing.mode(), GpuTimingMode::Hardware { timestamp_period_ns });
        assert!(timestamp_period_ns.is_finite() && timestamp_period_ns > 0.0);
        let target = OffscreenCaptureTarget::new(&gpu, 16, 16);
        for range in [0..1, 1..MAX_TIMESTAMP_PASSES + 2] {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let pass_count = range.end;
            for index in range {
                drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view, depth_slice: None, resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    timestamp_writes: timing.pass_writes(index),
                    ..Default::default()
                }));
            }
            timing.resolve_passes(&mut encoder, pass_count);
            gpu.queue.submit(Some(encoder.finish()));
        }
        assert!(timing.pool_exhausted());
        let durations = timing.finish(&gpu).unwrap();
        let measured = (0..MAX_TIMESTAMP_PASSES).map(|index| durations.gpu_time_ms(index).unwrap());
        assert!(measured.clone().all(|ms| ms.is_finite() && ms >= 0.0));
        assert_eq!(durations.total_gpu_time_ms(), Some(measured.sum()));
        assert_eq!(durations.gpu_time_ms(MAX_TIMESTAMP_PASSES), None);
        assert_eq!(durations.gpu_time_ms(MAX_TIMESTAMP_PASSES + 1), None);
        eprintln!("pass timing verified on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
    }
}

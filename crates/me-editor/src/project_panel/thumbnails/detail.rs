//! Independent, single-selection Inspector raster. A dense Project view may
//! reduce its atlas tiles to 40px without changing the selected asset's detail.
use super::{atlas, cache};
use me_gpu::{GpuDevice, wgpu};

#[derive(Default)]
pub(super) struct Detail {
    pub(super) cache: cache::Cache,
    pub(super) atlas: Option<atlas::Atlas>,
}

#[derive(PartialEq, Eq)]
pub(super) enum Status {
    Hidden,
    Pending,
    Ready,
    Fallback,
}

impl Detail {
    pub(super) fn prepare(
        &mut self,
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        pipeline: &mut Option<wgpu::RenderPipeline>,
        size: [u32; 2],
        cells: &[atlas::Cell<'_>],
        revision: u64,
        capture: bool,
    ) -> Status {
        let Some(first) = cells.first() else {
            self.cache.clear();
            self.atlas = None;
            return Status::Hidden;
        };
        let layout = atlas::Layout::detail(gpu.device.limits().max_texture_dimension_2d);
        self.cache.begin(revision, layout.edge);
        let queued = self.cache.request_detail(first.source, capture);
        let entry = self.cache.visible(first.source);
        if entry.is_none_or(|entry| entry.pixels.is_none()) {
            // Never display the last selection while loading a different file.
            if let Some(atlas) = &mut self.atlas {
                atlas.clear_draws();
            }
            // Complex scenes can exhaust the fixed fragment budget at full resolution.
            // Let them use the ordinary thumbnail path without lifting that budget.
            return if queued && entry.is_none() && !capture {
                Status::Pending
            } else {
                Status::Fallback
            };
        }
        let atlas = self.atlas.get_or_insert_with(|| {
            let shared = pipeline.get_or_insert_with(|| atlas::pipeline(gpu, format));
            atlas::Atlas::new(gpu, format, shared.clone(), layout)
        });
        atlas.update(gpu, size, cells, &self.cache, capture);
        Status::Ready
    }
}

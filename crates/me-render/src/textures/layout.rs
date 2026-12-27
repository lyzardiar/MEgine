use me_gpu::GpuDevice;

/// Material counts and the texture cap of a scene ready to open.
#[derive(Clone, Copy)]
pub struct MaterialTexturePlan {
    counts: [u32; 4],
    max_size: u32,
}

impl MaterialTexturePlan {
    pub fn new(counts: [u32; 4], max_size: u32) -> Self { Self { counts, max_size } }

    pub fn target_sizes(self, gpu: &GpuDevice) -> (u32, u32, u32, u32) {
        let [a, n, o, e] = self.layout(gpu.caps.is_software, gpu.device.limits().max_texture_array_layers).sizes;
        (a, n, o, e)
    }

    pub(super) fn layout(self, software: bool, device_max: u32) -> TextureLayout {
        let layers = layers_for_scene(device_max, self.counts);
        let [a, n, o, e] = layers;
        let sizes = if software {
            [256, 256, 256, 128]
        } else {
            [
                if a <= 40 { 2048 } else if a <= 260 { 1024 } else { 512 },
                if n <= 40 { 2048 } else if n <= 180 { 1024 } else { 512 },
                if o <= 40 { 2048 } else if o <= 180 { 1024 } else { 512 },
                if e <= 24 { 1024 } else if e <= 64 { 512 } else { 256 },
            ]
        };
        let cap = self.max_size.clamp(1, 2048);
        TextureLayout { sizes: sizes.map(|size| size.min(cap)), layers }
    }
}

pub(super) fn layers_for_scene(device_max: u32, [a, n, o, e]: [u32; 4]) -> [u32; 4] {
    let limit = device_max.min(320);
    [a.saturating_add(4).clamp(16, limit), n.saturating_add(4).clamp(16, limit), o.saturating_add(4).clamp(16, limit), e.saturating_add(4).clamp(8, device_max.min(128))]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextureLayout {
    pub(super) sizes: [u32; 4],
    pub(super) layers: [u32; 4],
}

impl TextureLayout {
    pub(super) fn web_compact(non_default_layers: [u32; 4], device_max: u32) -> Result<Self, String> {
        let layers = non_default_layers.map(|count| u64::from(count) + 1);
        if let Some((role, required)) = ["Base", "Normal", "ORM", "Emissive"].into_iter().zip(layers).find(|&(_, required)| required > u64::from(device_max)) {
            return Err(format!("{role} needs {required} texture layers including layer zero, but the device supports {device_max}"));
        }
        Ok(Self { sizes: [512, 512, 512, 256], layers: layers.map(|count| count as u32) })
    }

    pub(super) fn defaults(software: bool, device_max: u32) -> Self {
        let (sizes, maps, emissive) = if software {
            ([256, 256, 256, 128], device_max.clamp(16, 64), device_max.clamp(8, 32))
        } else {
            ([512, 512, 512, 256], device_max.clamp(32, 64), device_max.clamp(16, 32))
        };
        Self { sizes, layers: [maps, maps, maps, emissive] }
    }

    pub(super) fn keep_same_size_capacity(mut self, previous: Self) -> Self {
        for slot in 0..4 {
            if self.sizes[slot] == previous.sizes[slot] { self.layers[slot] = self.layers[slot].max(previous.layers[slot]); }
        }
        self
    }
}

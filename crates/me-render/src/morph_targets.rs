//! GPU blend shape / morph target storage buffers and per-frame weight packing.

use bytemuck::{Pod, Zeroable};
use me_gpu::{wgpu, GpuDevice};
use std::collections::HashMap;

pub const MAX_MORPH_TARGETS: u32 = 32;
pub const INITIAL_MORPH_DELTAS: u32 = 256;
pub const MAX_MORPH_DELTAS: u32 = 1_048_576;
pub const MAX_MORPH_WEIGHTS: u32 = 16_384;

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct MorphDeltaGpu {
    pub dpos: [f32; 4],
    pub dnorm: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<MorphDeltaGpu>() == 32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphMeshEntry {
    pub delta_base: u32,
    pub vertex_count: u32,
    pub target_count: u32,
    pub max_displacement: f32,
}

pub(crate) struct MorphGpuBuffer {
    pub(crate) deltas_buf: wgpu::Buffer,
    pub(crate) weights_buf: wgpu::Buffer,
    entries: HashMap<u32, MorphMeshEntry>,
    delta_cursor: u32,
    delta_capacity: u32,
    frame_weights: Vec<f32>,
    pub(crate) generation: u64,
}

impl MorphGpuBuffer {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let deltas_buf = create_deltas_buffer(gpu, INITIAL_MORPH_DELTAS);
        let dummy = MorphDeltaGpu::default();
        gpu.queue.write_buffer(&deltas_buf, 0, bytemuck::bytes_of(&dummy));

        let weights_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-morph-weights"),
            size: u64::from(MAX_MORPH_WEIGHTS) * std::mem::size_of::<f32>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&weights_buf, 0, bytemuck::bytes_of(&0.0f32));

        Self {
            deltas_buf,
            weights_buf,
            entries: HashMap::new(),
            delta_cursor: 1,
            delta_capacity: INITIAL_MORPH_DELTAS,
            frame_weights: vec![0.0],
            generation: 0,
        }
    }

    pub fn register_deltas(
        &mut self,
        gpu: &GpuDevice,
        mesh_id: u32,
        vertex_count: u32,
        targets: &[(&[[f32; 3]], &[[f32; 3]])],
    ) -> Option<MorphMeshEntry> {
        let target_count = targets.len().min(MAX_MORPH_TARGETS as usize) as u32;
        if vertex_count == 0 || target_count == 0 {
            return None;
        }
        let total = vertex_count.checked_mul(target_count)?;
        let new_end = self.delta_cursor.checked_add(total)?;
        let stride = std::mem::size_of::<MorphDeltaGpu>() as u64;
        let device_max = (gpu.device.limits().max_buffer_size
            .min(u64::from(gpu.device.limits().max_storage_buffer_binding_size))
            / stride)
            .min(u64::from(MAX_MORPH_DELTAS)) as u32;
        if new_end > device_max {
            tracing::warn!(mesh_id, new_end, device_max, "morph delta buffer capacity exceeded");
            return None;
        }
        if new_end > self.delta_capacity {
            let mut new_cap = self.delta_capacity.max(INITIAL_MORPH_DELTAS);
            while new_cap < new_end {
                new_cap = new_cap.saturating_mul(2).min(device_max);
            }
            let next_buf = create_deltas_buffer(gpu, new_cap);
            let copy_bytes = u64::from(self.delta_cursor) * stride;
            let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("me-render-morph-grow"),
            });
            enc.copy_buffer_to_buffer(&self.deltas_buf, 0, &next_buf, 0, copy_bytes);
            gpu.queue.submit([enc.finish()]);
            self.deltas_buf = next_buf;
            self.delta_capacity = new_cap;
            self.generation = self.generation.wrapping_add(1);
        }

        let mut packed = Vec::with_capacity(total as usize);
        let mut max_displacement = 0.0f32;
        for (pos_deltas, norm_deltas) in targets.iter().take(target_count as usize) {
            let mut target_max = 0.0f32;
            for v in 0..vertex_count as usize {
                let dp = sanitize_vec3(pos_deltas.get(v).copied().unwrap_or([0.0; 3]));
                let dn = sanitize_vec3(norm_deltas.get(v).copied().unwrap_or([0.0; 3]));
                let len = (dp[0] * dp[0] + dp[1] * dp[1] + dp[2] * dp[2]).sqrt();
                if len > target_max {
                    target_max = len;
                }
                packed.push(MorphDeltaGpu {
                    dpos: [dp[0], dp[1], dp[2], 0.0],
                    dnorm: [dn[0], dn[1], dn[2], 0.0],
                });
            }
            max_displacement += target_max;
        }

        let delta_base = self.delta_cursor;
        gpu.queue.write_buffer(&self.deltas_buf, u64::from(delta_base) * stride, bytemuck::cast_slice(&packed));
        self.delta_cursor = new_end;
        let entry = MorphMeshEntry { delta_base, vertex_count, target_count, max_displacement };
        self.entries.insert(mesh_id, entry);
        Some(entry)
    }

    pub fn entry(&self, mesh_id: u32) -> Option<MorphMeshEntry> {
        self.entries.get(&mesh_id).copied()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.delta_cursor = 1;
        self.begin_frame();
    }

    pub fn begin_frame(&mut self) {
        self.frame_weights.clear();
        self.frame_weights.push(0.0);
    }

    pub fn append_weights(&mut self, weights: &[f32], max_targets: u32) -> (u32, u32) {
        let wanted = weights.len().min(max_targets as usize).min(MAX_MORPH_TARGETS as usize);
        let offset = self.frame_weights.len();
        let available = (MAX_MORPH_WEIGHTS as usize).saturating_sub(offset);
        let count = wanted.min(available);
        if count == 0 {
            return (0, 0);
        }
        for &w in &weights[..count] {
            self.frame_weights.push(if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 });
        }
        (offset as u32, count as u32)
    }

    pub fn upload_weights(&self, queue: &wgpu::Queue) {
        if !self.frame_weights.is_empty() {
            queue.write_buffer(&self.weights_buf, 0, bytemuck::cast_slice(&self.frame_weights));
        }
    }
}

fn create_deltas_buffer(gpu: &GpuDevice, capacity: u32) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("me-render-morph-deltas"),
        size: u64::from(capacity) * std::mem::size_of::<MorphDeltaGpu>() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        if v[0].is_finite() { v[0] } else { 0.0 },
        if v[1].is_finite() { v[1] } else { 0.0 },
        if v[2].is_finite() { v[2] } else { 0.0 },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbr_resources::{pbr_forward_wgsl, shadow_wgsl, GpuDrawObject};
    use wgpu::naga::{ShaderStage, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn gpu_draw_object_368_byte_layout_and_morph_shaders_validate() {
        assert_eq!(std::mem::size_of::<GpuDrawObject>(), 368);
        assert_eq!(std::mem::offset_of!(GpuDrawObject, morph_info), 256);
        assert_eq!(std::mem::offset_of!(GpuDrawObject, lightmap_uv_st), 272);
        assert_eq!(std::mem::offset_of!(GpuDrawObject, lightmap_params), 288);
        assert_eq!(std::mem::offset_of!(GpuDrawObject, custom_params), 304);
        for (name, source) in [
            ("pbr_forward_vulkan", pbr_forward_wgsl(wgpu::Backend::Vulkan)),
            ("pbr_forward_gl", pbr_forward_wgsl(wgpu::Backend::Gl)),
            ("shadow", shadow_wgsl()),
        ] {
            let module = wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
            let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("GpuDrawObject")).unwrap();
            let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("{name}: struct"); };
            assert_eq!(*span as usize, 368, "{name}: span");
            let off = members.iter().find(|m| m.name.as_deref() == Some("morph_info")).unwrap().offset as usize;
            assert_eq!(off, 256, "{name}: morph_info offset");
            let cp_off = members.iter().find(|m| m.name.as_deref() == Some("custom_params")).unwrap().offset as usize;
            assert_eq!(cp_off, 304, "{name}: custom_params offset");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn morph_forward_and_shadow_vertex_translate_to_gles310() {
        use wgpu::naga::back::{glsl, pipeline_constants::process_overrides};
        let options = glsl::Options { version: glsl::Version::Embedded { version: 310, is_webgl: false }, ..Default::default() };
        for (name, source, entries) in [
            ("pbr_forward", pbr_forward_wgsl(wgpu::Backend::Gl), &["vs_main", "vs_main_skinned", "vs_wire", "vs_wire_skinned"][..]),
            ("shadow", shadow_wgsl(), &["vs_shadow", "vs_shadow_skinned"][..]),
        ] {
            let module = wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
            let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
            for &entry in entries {
                let (m, i) = process_overrides(&module, &info, Some((ShaderStage::Vertex, entry)), &Default::default()).unwrap();
                let pipeline = glsl::PipelineOptions { shader_stage: ShaderStage::Vertex, entry_point: entry.into(), multiview: None };
                glsl::Writer::new(String::new(), &m, &i, &options, &pipeline, Default::default())
                    .unwrap()
                    .write()
                    .unwrap_or_else(|e| panic!("{name}::{entry}: {e}"));
            }
        }
    }

    #[test]
    fn morph_buffer_grows_clamps_weights_and_bumps_generation() {
        let gpu = GpuDevice::new_headless(Default::default()).expect("gpu");
        let mut buf = MorphGpuBuffer::new(&gpu);
        assert_eq!(buf.generation, 0);
        let pos = vec![[1.0, 2.0, 0.0]; 300];
        let norm = vec![[0.0, 1.0, 0.0]; 300];
        let entry = buf.register_deltas(&gpu, 7, 300, &[(&pos, &norm)]).expect("register");
        assert_eq!(entry.delta_base, 1);
        assert_eq!(entry.vertex_count, 300);
        assert_eq!(entry.target_count, 1);
        assert!(buf.generation >= 1, "resize must bump generation");
        assert!((entry.max_displacement - 5.0f32.sqrt()).abs() < 1e-4);

        buf.begin_frame();
        let (off, count) = buf.append_weights(&[-0.5, 0.25, 2.5, f32::NAN], 4);
        assert_eq!((off, count), (1, 4));
        assert_eq!(&buf.frame_weights[1..], &[0.0, 0.25, 1.0, 0.0]);
        buf.clear();
        assert!(buf.entry(7).is_none());
    }
}

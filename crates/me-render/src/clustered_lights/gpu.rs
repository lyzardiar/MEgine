//! GPU compute pipeline and persistent cluster buffers for Clustered Forward+ lighting.

use super::{CLUSTER_GRID_X, CLUSTER_GRID_Y, CLUSTER_GRID_Z, CLUSTER_INDICES_LEN, TOTAL_CLUSTERS};
use bytemuck::{Pod, Zeroable};
use me_base::Mat4;
use me_gpu::{wgpu, GpuDevice};
use std::sync::OnceLock;

const CLUSTER_LIGHTS_WGSL: &str = include_str!("../shaders/cluster_lights.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ClusterCullUniform {
    pub(crate) view: [[f32; 4]; 4],
    pub(crate) inv_proj: [[f32; 4]; 4],
    pub(crate) near_far: [f32; 4],
    pub(crate) grid: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<ClusterCullUniform>() == 160);

struct ClusterComputePipeline {
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
}

pub(crate) struct ClusteredLightBuffers {
    pub(crate) grid_buf: wgpu::Buffer,
    pub(crate) indices_buf: wgpu::Buffer,
    compute: OnceLock<Option<ClusterComputePipeline>>,
}

impl ClusteredLightBuffers {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let grid_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-cluster-grid"),
            size: (TOTAL_CLUSTERS * std::mem::size_of::<[u32; 2]>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indices_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-cluster-indices"),
            size: (CLUSTER_INDICES_LEN * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            grid_buf,
            indices_buf,
            compute: OnceLock::new(),
        }
    }

    pub(crate) fn upload_cpu(&self, gpu: &GpuDevice, grid: &[[u32; 2]], indices: &[u32]) {
        if !grid.is_empty() {
            gpu.queue.write_buffer(&self.grid_buf, 0, bytemuck::cast_slice(grid));
        }
        if !indices.is_empty() {
            gpu.queue.write_buffer(&self.indices_buf, 0, bytemuck::cast_slice(indices));
        }
    }

    fn compute_pipeline(&self, gpu: &GpuDevice) -> Option<&ClusterComputePipeline> {
        self.compute
            .get_or_init(|| {
                if super::ClusteredLightBackend::select(gpu, true) != super::ClusteredLightBackend::GpuCompute {
                    return None;
                }
                let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("me-render-cluster-lights-cs"),
                    source: wgpu::ShaderSource::Wgsl(CLUSTER_LIGHTS_WGSL.into()),
                });
                let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("me-render-cluster-lights-bgl"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: true },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                });
                let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("me-render-cluster-lights-pl"),
                    bind_group_layouts: &[Some(&bgl)],
                    immediate_size: 0,
                });
                let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("me-render-cluster-lights-pipe"),
                    layout: Some(&pl),
                    module: &shader,
                    entry_point: Some("cs_cluster_lights"),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("me-render-cluster-cull-u"),
                    size: std::mem::size_of::<ClusterCullUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                Some(ClusterComputePipeline { pipeline, bgl, uniform_buf })
            })
            .as_ref()
    }

    pub(crate) fn prepare_dispatch(
        &self,
        gpu: &GpuDevice,
        lights_buf: &wgpu::Buffer,
        view: Mat4,
        proj: Mat4,
        near: f32,
        far: f32,
        light_count: u32,
    ) -> Option<ClusterLightCullPass> {
        let cs = self.compute_pipeline(gpu)?;
        let uniform = ClusterCullUniform {
            view: view.to_cols_array_2d(),
            inv_proj: proj.inverse().to_cols_array_2d(),
            near_far: [near, far, 0.0, 0.0],
            grid: [CLUSTER_GRID_X, CLUSTER_GRID_Y, CLUSTER_GRID_Z, light_count],
        };
        gpu.queue.write_buffer(&cs.uniform_buf, 0, bytemuck::bytes_of(&uniform));
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-cluster-lights-bg"),
            layout: &cs.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: cs.uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.grid_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: self.indices_buf.as_entire_binding() },
            ],
        });
        Some(ClusterLightCullPass {
            pipeline: cs.pipeline.clone(),
            bind_group,
        })
    }
}

pub(crate) struct ClusterLightCullPass {
    pipeline: wgpu::ComputePipeline,
    bind_group: wgpu::BindGroup,
}

impl ClusterLightCullPass {
    pub(crate) fn encode(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cluster_light_cull"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.dispatch_workgroups(CLUSTER_GRID_X / 4, CLUSTER_GRID_Y / 3, CLUSTER_GRID_Z / 4);
    }
}

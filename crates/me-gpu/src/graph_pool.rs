//! Physical transient render target cache indexed by aliased slot ID.

use super::ResourceDesc;
use crate::GpuDevice;
use std::collections::VecDeque;

struct TransientTexture {
    desc: ResourceDesc,
    view: wgpu::TextureView,
}

const MAX_IDLE_TEXTURES: usize = 12;

/// Physical transient render target cache indexed by aliased slot ID.
#[derive(Default)]
pub struct TransientTexturePool {
    slots: Vec<Option<TransientTexture>>,
    // One attachment required by a visible viewport may temporarily leave its
    // active slot while another viewport renders. Never share a live slot.
    frame_desc: Option<ResourceDesc>,
    frame_texture: Option<TransientTexture>,
    idle: VecDeque<(TransientTexture, u64)>,
    idle_byte_budget: u64,
    idle_bytes: u64,
    allocations: u64,
    generation: u64,
    pub(super) slot_descs_scratch: Vec<Option<ResourceDesc>>,
    pub(super) views_scratch: Vec<Option<wgpu::TextureView>>,
}

impl TransientTexturePool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Monotonic version counter bumped only when a transient texture is actually
    /// dropped or evicted (via `clear()`, `evict_idle()`, reservation drops, or
    /// `retain_idle()` drop paths).
    #[inline]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Retain recently displaced textures between sequential graphs of different sizes.
    /// The budget applies to the estimated texel bytes of idle resources only.
    pub fn set_idle_byte_budget(&mut self, bytes: u64) {
        self.idle_byte_budget = bytes;
        while self.idle_bytes > bytes && self.evict_idle() {}
    }

    /// Call between frames with the one large target needed by a visible view.
    /// Passing None retires that view's reservation, including any active slot.
    pub fn set_frame_attachment(&mut self, desc: Option<ResourceDesc>) {
        if self.frame_desc == desc {
            return;
        }
        let mut dropped = false;
        if let Some(old) = self.frame_desc
            && let Some(index) = self
                .slots
                .iter()
                .position(|slot| slot.as_ref().is_some_and(|t| t.desc == old))
        {
            // Discard the suffix starting at the retired reserved attachment.
            dropped |= self.slots[index..].iter().any(Option::is_some);
            self.slots.truncate(index);
        }
        if self.frame_texture.take().is_some() {
            dropped = true;
        }
        if dropped {
            self.bump_generation();
        }
        self.frame_desc = desc;
    }

    pub fn clear(&mut self) {
        let had_textures = self.slots.iter().any(Option::is_some)
            || !self.idle.is_empty()
            || self.frame_texture.is_some();
        self.slots.clear();
        self.frame_desc = None;
        self.frame_texture = None;
        self.idle.clear();
        self.idle_bytes = 0;
        if had_textures {
            self.bump_generation();
        }
    }

    pub fn ensure_slot(&mut self, gpu: &GpuDevice, slot_idx: usize, desc: ResourceDesc) {
        if self
            .slots
            .get(slot_idx)
            .and_then(Option::as_ref)
            .is_some_and(|existing| existing.desc == desc)
        {
            return;
        }

        // Only idle textures can be rebound. Two live alias slots with identical
        // descriptors still require distinct storage.
        let next = if let Some(texture) = self.frame_texture.take_if(|texture| texture.desc == desc) {
            texture
        } else if let Some(index) = self.idle.iter().position(|(texture, _)| texture.desc == desc) {
            let (texture, bytes) = self.idle.remove(index).expect("idle texture index");
            self.idle_bytes -= bytes;
            texture
        } else {
            self.allocations += 1;
            Self::allocate(gpu, desc)
        };
        if slot_idx < self.slots.len() {
            if let Some(previous) = self.slots[slot_idx].replace(next) {
                self.retain_idle(previous);
            }
        } else {
            if slot_idx > self.slots.len() {
                self.slots.resize_with(slot_idx, || None);
            }
            self.slots.push(Some(next));
        }
    }

    fn allocate(gpu: &GpuDevice, desc: ResourceDesc) -> TransientTexture {
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-transient-rt"),
            size: wgpu::Extent3d {
                width: desc.width.max(1),
                height: desc.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: desc.sample_count.max(1),
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage: desc.usage,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        TransientTexture { desc, view }
    }

    fn retain_idle(&mut self, texture: TransientTexture) {
        if Some(texture.desc) == self.frame_desc && self.frame_texture.is_none() {
            self.frame_texture = Some(texture);
            return;
        }
        if self.idle_byte_budget == 0 {
            self.bump_generation();
            return;
        }
        let desc = texture.desc;
        let (bw, bh) = desc.format.block_dimensions();
        let Some(block_bytes) = desc.format.block_copy_size(None) else {
            self.bump_generation();
            return;
        };
        let bytes = u64::from(desc.width.max(1))
            .div_ceil(u64::from(bw))
            .saturating_mul(u64::from(desc.height.max(1)).div_ceil(u64::from(bh)))
            .saturating_mul(u64::from(block_bytes))
            .saturating_mul(u64::from(desc.sample_count.max(1)));
        if bytes > self.idle_byte_budget {
            self.bump_generation();
            return;
        }
        while self.idle.len() >= MAX_IDLE_TEXTURES
            || self.idle_bytes > self.idle_byte_budget - bytes
        {
            if !self.evict_idle() {
                break;
            }
        }
        self.idle.push_back((texture, bytes));
        self.idle_bytes += bytes;
    }

    fn evict_idle(&mut self) -> bool {
        let Some((_, bytes)) = self.idle.pop_front() else {
            return false;
        };
        self.idle_bytes -= bytes;
        self.bump_generation();
        true
    }

    #[inline]
    fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn view(&self, slot_idx: usize) -> &wgpu::TextureView {
        &self.slots[slot_idx]
            .as_ref()
            .expect("transient slot not populated")
            .view
    }

    /// Check whether this view is still owned by the pool outside the current graph's slot prefix.
    pub fn retains_unused_view(&self, view: &wgpu::TextureView, active_slots: usize) -> bool {
        self.slots
            .iter()
            .skip(active_slots)
            .flatten()
            .chain(self.frame_texture.iter())
            .chain(self.idle.iter().map(|(texture, _)| texture))
            .any(|texture| &texture.view == view)
    }

    pub fn probe_allocations(&self) -> u64 {
        self.allocations
    }

    pub fn physical_slot_count(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_desc(size: u32) -> ResourceDesc {
        ResourceDesc {
            width: size,
            height: size,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            sample_count: 1,
        }
    }

    #[test]
    fn transient_target_reuse_matches_descriptor_without_aliasing_live_slots_and_bounds_idle_memory() {
        let Ok(gpu) = GpuDevice::new_headless(crate::GpuDeviceConfig::default()) else {
            eprintln!("transient target reuse skipped: headless adapter unavailable");
            return;
        };
        let mut pool = TransientTexturePool::new();
        let budget = 64 * 64 * 4;
        pool.set_idle_byte_budget(budget);
        let desc = test_desc;
        pool.ensure_slot(&gpu, 0, desc(32));
        pool.ensure_slot(&gpu, 1, desc(32));
        let scene = pool.view(0).clone();
        let tail = pool.view(1).clone();
        assert_ne!(scene, tail);
        assert!(!pool.retains_unused_view(&scene, 1));
        assert!(pool.retains_unused_view(&tail, 1));
        assert!(!pool.retains_unused_view(&tail, 2));
        pool.ensure_slot(&gpu, 0, desc(64));
        let inspector = pool.view(0).clone();
        pool.ensure_slot(&gpu, 0, desc(32));
        assert_eq!(&scene, pool.view(0));
        pool.ensure_slot(&gpu, 0, desc(64));
        assert_eq!(&inspector, pool.view(0));
        assert_eq!(pool.probe_allocations(), 3);

        let other_usage = ResourceDesc {
            usage: desc(32).usage | wgpu::TextureUsages::COPY_SRC,
            ..desc(32)
        };
        pool.ensure_slot(&gpu, 0, other_usage);
        assert_ne!(&scene, pool.view(0));
        assert_ne!(pool.view(0), pool.view(1));
        // The old 64×64 target fills the entire idle budget by itself.
        assert_eq!(pool.idle_bytes, budget);
        assert_eq!(pool.idle.len(), 1);
        assert!(pool.retains_unused_view(&inspector, 2));
        assert!(!pool.retains_unused_view(&scene, 2), "the idle budget evicted the previous view");
        pool.ensure_slot(&gpu, 0, desc(128));
        pool.ensure_slot(&gpu, 0, desc(8));
        assert!(pool.idle.iter().all(|(texture, _)| texture.desc != desc(128)));

        for size in 1..20 {
            pool.ensure_slot(&gpu, 0, desc(size));
        }
        assert_eq!(pool.idle.len(), MAX_IDLE_TEXTURES);
        assert!(pool.idle_bytes <= budget);
        pool.clear();
        assert_eq!(pool.physical_slot_count(), 0);
        assert!(pool.idle.is_empty());
        assert_eq!(pool.idle_bytes, 0);
        assert!(!pool.retains_unused_view(&tail, 0));
        assert!(!pool.retains_unused_view(&inspector, 0));

        // Keep one active primary attachment larger than the spare budget.
        pool.set_frame_attachment(Some(desc(128)));
        pool.ensure_slot(&gpu, 0, desc(128));
        let primary = pool.view(0).clone();
        pool.ensure_slot(&gpu, 1, desc(128));
        assert_ne!(pool.view(0), pool.view(1));
        pool.ensure_slot(&gpu, 0, desc(32));
        pool.ensure_slot(&gpu, 1, desc(32));
        assert_ne!(pool.view(0), pool.view(1));
        assert!(
            pool.retains_unused_view(&primary, 2),
            "the reserved attachment is outside both active slots"
        );
        let warmed = pool.probe_allocations();
        for _ in 0..5 {
            pool.set_frame_attachment(Some(desc(128)));
            pool.ensure_slot(&gpu, 0, desc(128));
            assert_eq!(pool.view(0), &primary);
            pool.ensure_slot(&gpu, 0, desc(32));
            assert_ne!(pool.view(0), pool.view(1));
        }
        assert_eq!(pool.probe_allocations(), warmed);
        assert!(pool.idle_bytes <= budget);
        pool.set_frame_attachment(None);
        assert!(pool.frame_texture.is_none());
        assert!(!pool.retains_unused_view(&primary, 0), "releasing the reservation drops the old view");
        pool.ensure_slot(&gpu, 0, desc(128));
        assert_ne!(pool.view(0), &primary);
        pool.set_frame_attachment(Some(desc(128)));
        pool.set_frame_attachment(None);
        assert_eq!(pool.physical_slot_count(), 0);
    }

    #[test]
    fn transient_pool_generation_and_sparse_slot_index() {
        let Ok(gpu) = GpuDevice::new_headless(crate::GpuDeviceConfig::default()) else {
            eprintln!("transient pool generation test skipped: headless adapter unavailable");
            return;
        };
        let mut pool = TransientTexturePool::new();
        assert_eq!(pool.generation(), 0);

        // Sparse slot creation pads missing indices with None without dropping any texture.
        pool.ensure_slot(&gpu, 5, test_desc(32));
        assert_eq!(pool.physical_slot_count(), 6);
        assert_eq!(pool.generation(), 0);

        // Re-ensuring identical descriptor is a no-op and does not bump generation.
        pool.ensure_slot(&gpu, 5, test_desc(32));
        assert_eq!(pool.generation(), 0);

        // Filling an empty gap slot allocates without dropping any texture.
        pool.ensure_slot(&gpu, 2, test_desc(16));
        assert_eq!(pool.generation(), 0);

        // Displacing into idle and reusing from idle does not drop any texture.
        pool.set_idle_byte_budget(64 * 64 * 4);
        pool.ensure_slot(&gpu, 5, test_desc(48));
        assert_eq!(pool.generation(), 0);
        assert_eq!(pool.idle.len(), 1);
        pool.ensure_slot(&gpu, 5, test_desc(32));
        assert_eq!(pool.generation(), 0);
        assert_eq!(pool.idle.len(), 1);

        // Moving a reserved attachment between active slot and frame_texture does not bump.
        pool.set_frame_attachment(Some(test_desc(128)));
        pool.ensure_slot(&gpu, 0, test_desc(128));
        pool.ensure_slot(&gpu, 0, test_desc(8));
        assert_eq!(pool.generation(), 0);
        // Retiring the reservation drops frame_texture and bumps generation.
        pool.set_frame_attachment(None);
        let g1 = pool.generation();
        assert!(g1 > 0);

        // Shrinking idle budget to 0 evicts idle textures and bumps generation.
        pool.set_idle_byte_budget(0);
        let g2 = pool.generation();
        assert!(g2 > g1);
        assert!(pool.idle.is_empty());

        // Replacing an occupied slot with budget 0 drops the old texture and bumps generation.
        pool.ensure_slot(&gpu, 5, test_desc(48));
        let g3 = pool.generation();
        assert!(g3 > g2);

        // Evicting from an already-empty idle queue does not bump generation.
        assert!(!pool.evict_idle());
        assert_eq!(pool.generation(), g3);

        // Clear bumps only when textures are actually present.
        pool.clear();
        let g4 = pool.generation();
        assert!(g4 > g3);
        assert_eq!(pool.physical_slot_count(), 0);
        pool.clear();
        assert_eq!(pool.generation(), g4);
    }
}

use super::{SpriteAssets, SpriteMemoryStats, file_stamp};
use crate::{SceneRenderer, frame_2d::Frame2d};
use me_gpu::wgpu;
use std::{collections::HashSet, future::Future, path::Path, task::{Context, Poll, Waker}};

#[derive(Default)]
pub(crate) struct Warmup {
    pub(super) used: HashSet<u16>,
    pub(super) upload_error: Option<String>,
}

pub struct StagedSpriteScene {
    frame: Frame2d,
    assets: Option<Result<SpriteAssets, String>>,
}

impl SceneRenderer {
    /// Resolve a scene using a detached texture table. Common slots share the actual GPU
    /// allocations, while replacement uploads and bind groups are owned by the staged frame.
    pub fn stage_sprite_scene(
        &mut self, project: &Path, current_assets: Option<&SpriteAssets>,
        prepare: impl FnOnce(&mut SceneRenderer, &mut Option<Result<SpriteAssets, String>>) -> Result<(), String>,
    ) -> Result<StagedSpriteScene, String> {
        self.stage_sprite_scene_with_assets(project, current_assets, None, prepare)
    }

    /// Reuse the freshly validated CPU resolver from the same scene load.
    /// The active texture slots remain isolated until all GPU checks pass.
    pub fn stage_sprite_scene_with_assets(
        &mut self, project: &Path, current_assets: Option<&SpriteAssets>, checked: Option<SpriteAssets>,
        prepare: impl FnOnce(&mut SceneRenderer, &mut Option<Result<SpriteAssets, String>>) -> Result<(), String>,
    ) -> Result<StagedSpriteScene, String> {
        let mut staged = Frame2d::default();
        staged.textures = self.frame_2d.textures.as_ref().map(me_gpu::BindlessTextureTable::fork);
        staged.sprite_binding_generation = self.frame_2d.sprite_binding_generation;
        staged.sprite_slot_generations = self.frame_2d.sprite_slot_generations.clone();
        staged.retired_sprite_slots = self.frame_2d.retired_sprite_slots.clone();
        staged.scene_sprite_warmup = Some(Warmup::default());
        let active = std::mem::replace(&mut self.frame_2d, staged);
        let sources = checked.filter(|sources| sources.project == project)
            .map_or_else(|| SpriteAssets::open(project), Ok);
        let mut assets = Some(sources.map(|mut assets| {
            if let Some(current) = current_assets.filter(|current| current.project == project) { assets.seed_resident(current); }
            assets.resident.staged_stamps = Some(Default::default());
            assets
        }));
        let gpu = self.gpu.clone();
        let memory = gpu.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = gpu.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = prepare(self, &mut assets);
        if let Some(Ok(assets)) = &mut assets { assets.resident.staged_stamps = None; }
        let mut frame = std::mem::replace(&mut self.frame_2d, active);
        let warmup = frame.scene_sprite_warmup.take().expect("staged sprite resources");
        let submitted = frame.sprite_binding_generation != self.frame_2d.sprite_binding_generation;
        let completed = if submitted {
            gpu.queue.submit([]);
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|error| error.to_string())
        } else { Ok(()) };
        let errors = [validation, internal, memory].map(|scope| {
            match std::pin::pin!(scope.pop()).poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Ready(error) => error.map(|error| error.to_string()),
                Poll::Pending => Some("GPU upload validation did not complete".into()),
            }
        });
        completed?;
        if let Some(error) = warmup.upload_error.or_else(|| errors.into_iter().flatten().next()) {
            return Err(format!("scene texture upload: {error}"));
        }
        result?;
        if let Some(table) = frame.textures.as_mut() { frame.retired_sprite_slots = table.retain_slots(&warmup.used); }
        frame.sprite_slot_generations.retain(|slot, _| warmup.used.contains(slot));
        if let Some(Ok(assets)) = &mut assets { assets.retain_resident(&warmup.used); }
        Ok(StagedSpriteScene { frame, assets })
    }

    pub fn commit_sprite_scene(&mut self, staged: StagedSpriteScene) -> Option<Result<SpriteAssets, String>> {
        self.invalidate_frame_debug_resources();
        self.frame_2d = staged.frame;
        staged.assets
    }

    pub fn resident_sprite_slots(&self) -> Vec<(u16, u64)> {
        self.frame_2d.textures.as_ref().map_or_else(Vec::new, |table| table.resident_slots()
            .map(|slot| (slot, self.frame_2d.sprite_slot_generations.get(&slot).copied().unwrap_or_default())).collect())
    }

    /// Counts each resident Sprite slot once, including shared atlas pages.
    pub fn sprite_memory_stats(&self) -> SpriteMemoryStats {
        let mut stats = SpriteMemoryStats::default();
        let Some(table) = &self.frame_2d.textures else { return stats; };
        for slot in table.resident_slots().filter(|slot| self.frame_2d.sprite_slot_generations.contains_key(slot)) {
            stats.resident_slots += 1;
            let texture = table.texture_view(slot).texture();
            if let Some(bytes) = texture_payload_bytes(texture.size(), texture.dimension(), texture.format(), texture.mip_level_count(), texture.sample_count()) {
                stats.known_payload_bytes += bytes;
            } else {
                stats.unknown_payload_slots += 1;
            }
        }
        stats
    }

    pub(super) fn mark_scene_sprite_used(&mut self, slot: u16) {
        if let Some(warmup) = &mut self.frame_2d.scene_sprite_warmup { warmup.used.insert(slot); }
    }
}

impl SpriteAssets {
    fn seed_resident(&mut self, current: &Self) {
        let sizes = std::mem::take(&mut self.resident.source_sizes);
        self.resident = current.resident.clone();
        self.resident.pages.retain(|&(guid, page), cached| {
            self.atlas.is_current(guid) && self.atlas.manifest(guid).and_then(|manifest| self.atlas.page_path(manifest, page)) == cached.path
                && cached.path.as_deref().and_then(file_stamp) == cached.modified && cached.image.is_ok()
        });
        // Dimensions validated in this new transaction carry fresh file stamps.
        self.resident.source_sizes = sizes;
    }

    fn retain_resident(&mut self, used: &HashSet<u16>) {
        self.resident.source_slots.retain(|_, slot| used.contains(slot));
        self.resident.sources.retain(|_, source| used.contains(&source.image.gpu.texture));
        self.resident.page_slots.retain(|_, slot| used.contains(slot));
        self.resident.pages.retain(|_, page| page.image.as_ref().is_ok_and(|image| used.contains(&image.gpu.texture)));
    }
}

fn texture_payload_bytes(size: wgpu::Extent3d, dimension: wgpu::TextureDimension, format: wgpu::TextureFormat, mips: u32, samples: u32) -> Option<u64> {
    let (block_w, block_h) = format.block_dimensions();
    let block_bytes = u64::from(format.block_copy_size(None)?);
    let edge = |n: u32, mip: u32| u64::from(n.checked_shr(mip).unwrap_or(0).max(1));
    Some((0..mips).map(|mip| {
        let width = edge(size.width, mip).div_ceil(u64::from(block_w));
        let height = edge(size.height, mip).div_ceil(u64::from(block_h));
        let depth = if dimension == wgpu::TextureDimension::D3 { edge(size.depth_or_array_layers, mip) } else { u64::from(size.depth_or_array_layers) };
        width * height * depth * block_bytes * u64::from(samples)
    }).sum())
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn sprite_payload_counts_compressed_blocks_at_small_mips() {
        let size = wgpu::Extent3d { width: 8, height: 8, depth_or_array_layers: 1 };
        assert_eq!(texture_payload_bytes(size, wgpu::TextureDimension::D2, wgpu::TextureFormat::Bc1RgbaUnorm, 4, 1), Some(56));
    }

    #[test]
    fn sprite_payload_counts_all_array_layers_and_reports_unknown_formats() {
        let size = wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 2 };
        assert_eq!(texture_payload_bytes(size, wgpu::TextureDimension::D2, wgpu::TextureFormat::Rgba8Unorm, 3, 1), Some(168));
        assert_eq!(texture_payload_bytes(size, wgpu::TextureDimension::D2, wgpu::TextureFormat::Depth24Plus, 1, 1), None);
    }
}

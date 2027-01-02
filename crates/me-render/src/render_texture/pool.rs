use super::RenderTextureState;
use crate::{CanvasDraw, ExtractedScene, FrameTarget, SceneRenderer, SpriteTexture};
use me_asset::RenderTextureAssetSource;
use me_base::AssetGuid;
use me_gpu::{BindlessTextureTable, LightMap2DRenderer, wgpu};
use std::collections::{HashMap, HashSet};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const MAX_ENTRIES: usize = 64;
const MAX_BYTES: u64 = if cfg!(any(target_arch = "wasm32", target_os = "android")) { 128 << 20 } else { 256 << 20 };

#[derive(Default)]
pub(crate) struct RenderTexturePool {
    entries: HashMap<AssetGuid, Entry>,
    lightmap: Option<LightMap2DRenderer>,
    bloom: Option<crate::pbr_pipeline::BloomMipPyramid>,
    pixel_perfect: crate::pixel_perfect::PixelPerfectRenderer,
    world_masks: crate::sprite_mask::WorldMaskRenderer,
    #[cfg(all(feature = "assets", feature = "editor-gizmos"))]
    pub(crate) auxiliary: Option<AuxiliaryFrame>,
}

#[cfg(all(feature = "assets", feature = "editor-gizmos"))]
pub(crate) struct AuxiliaryFrame {
    pub guid: AssetGuid,
    pub name: String,
    pub size: [u32; 2],
    pub slot: u16,
    pub has_depth: bool,
    pub scene: ExtractedScene,
    pub primitives: Vec<me_gpu::OrderedPrimitive>,
    pub glyphs: Option<me_gpu::GlyphAtlas>,
}

struct Entry {
    slot: u16,
    size: [u32; 2],
    has_depth: bool,
    targets: Option<Targets>,
    needs_clear: bool,
}

#[derive(Clone)]
struct Targets {
    attachment: wgpu::Texture,
    color: wgpu::TextureView,
    sampled: wgpu::Texture,
    depth: Option<wgpu::TextureView>,
}

impl Entry {
    fn bytes(&self) -> u64 { allocation_bytes(self.size, self.has_depth) }
}

fn allocation_bytes([w, h]: [u32; 2], depth: bool) -> u64 { 4 * u64::from(w) * u64::from(h) * (2 + u64::from(depth)) }

impl SceneRenderer {
    /// Returns (resident texture bytes, reserved bindless slots) for the Render Texture pool.
    pub fn render_texture_pool_usage(&self) -> (u64, usize) {
        let (bytes, _, reserved_slots) = self.render_texture_pool_memory();
        (bytes, reserved_slots)
    }

    /// Returns (estimated backing bytes, active targets, reserved bindless slots).
    pub fn render_texture_pool_memory(&self) -> (u64, usize, usize) {
        let entries = &self.render_textures.entries;
        let (bytes, active) = entries.values().filter(|entry| entry.targets.is_some())
            .fold((0, 0), |(bytes, active), entry| (bytes + entry.bytes(), active + 1));
        (bytes, active, entries.len())
    }

    pub fn retain_render_textures(&mut self, active: &HashSet<AssetGuid>) {
        #[cfg(all(feature = "assets", feature = "editor-gizmos"))]
        { self.render_textures.auxiliary = None; }
        let Some(table) = self.frame_2d.textures.as_mut() else { return; };
        self.render_textures.entries.retain(|guid, entry| {
            if active.contains(guid) { return true; }
            table.release_external(entry.slot);
            self.frame_2d.sprites.remove(&(*guid, 0));
            self.frame_2d.sprite_binding_generation += 1;
            false
        });
    }

    pub fn suspend_render_textures(&mut self) {
        #[cfg(all(feature = "assets", feature = "editor-gizmos"))]
        { self.render_textures.auxiliary = None; }
        if let Some(table) = self.frame_2d.textures.as_mut() {
            for entry in self.render_textures.entries.values_mut() {
                table.park_external(entry.slot);
                entry.targets = None;
                entry.needs_clear = true;
            }
        }
        self.render_textures.lightmap = None;
        self.render_textures.bloom = None;
        self.render_textures.pixel_perfect = Default::default();
        self.render_textures.world_masks = Default::default();
    }

    pub fn render_texture_limit(&self) -> u32 { self.gpu.device.limits().max_texture_dimension_2d.max(1) }

    pub fn plan_render_texture_residency<'a>(&self, requests: impl IntoIterator<Item = (&'a RenderTextureAssetSource, [u32; 2])>) -> HashSet<AssetGuid> {
        let limit = self.render_texture_limit();
        let mut admitted = HashSet::new();
        let mut bytes = 0;
        for (source, size) in requests {
            let cost = allocation_bytes(size.map(|side| side.min(limit)), source.descriptor.has_depth);
            if admitted.len() < MAX_ENTRIES && bytes + cost <= MAX_BYTES && admitted.insert(source.guid) { bytes += cost; }
        }
        admitted
    }

    pub fn prepare_render_texture_replacements<'a>(&mut self, requests: impl IntoIterator<Item = (&'a RenderTextureAssetSource, [u32; 2])>) {
        let limit = self.render_texture_limit();
        let Some(table) = self.frame_2d.textures.as_mut() else { return; };
        for (source, size) in requests {
            if let Some(entry) = self.render_textures.entries.get_mut(&source.guid)
                && (entry.size != size.map(|side| side.min(limit)) || entry.has_depth != source.descriptor.has_depth) {
                table.park_external(entry.slot);
                entry.targets = None;
            }
        }
    }

    pub fn ensure_render_texture(&mut self, source: &RenderTextureAssetSource, requested: [u32; 2]) -> Option<(RenderTextureState, SpriteTexture)> {
        let size = requested.map(|side| side.min(self.render_texture_limit()));
        let entries = &mut self.render_textures.entries;
        let existing = entries.get(&source.guid);
        let has_depth = source.descriptor.has_depth;
        let needs_targets = existing.is_none_or(|entry| entry.size != size || entry.has_depth != has_depth || entry.targets.is_none());
        if needs_targets {
            let bytes: u64 = entries.values().filter(|entry| entry.targets.is_some()).map(Entry::bytes).sum();
            let previous = existing.filter(|entry| entry.targets.is_some()).map_or(0, Entry::bytes);
            if (existing.is_none() && entries.len() >= MAX_ENTRIES) || bytes - previous + allocation_bytes(size, has_depth) > MAX_BYTES { return None; }
            let device = &self.gpu.device;
            let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
            let make = |format, usage| device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&source.descriptor.name), size: extent, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[],
            });
            use wgpu::TextureUsages as U;
            let attachment = make(FORMAT, U::RENDER_ATTACHMENT | U::COPY_SRC);
            let sampled = make(FORMAT, U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC);
            let targets = Targets { color: attachment.create_view(&Default::default()), attachment,
                depth: has_depth.then(|| make(wgpu::TextureFormat::Depth32Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING).create_view(&Default::default())),
                sampled };
            let view = targets.sampled.create_view(&Default::default());
            let table = self.frame_2d.textures.get_or_insert_with(|| BindlessTextureTable::new(&self.gpu, 128));
            let slot = if let Some(entry) = existing {
                table.replace_external(entry.slot, targets.sampled.clone(), view);
                entry.slot
            } else { table.register_external(targets.sampled.clone(), view)? };
            entries.insert(source.guid, Entry { slot, size, has_depth, targets: Some(targets), needs_clear: true });
            self.frame_2d.sprite_binding_generation += 1;
        }
        let slot = entries[&source.guid].slot;
        let sprite = SpriteTexture { texture: slot, texture_size: size, rect_px: [0, 0, size[0], size[1]],
            filter: crate::sprite_pass::sprite_filter(source.descriptor.filter_mode), ..Default::default() };
        if self.frame_2d.sprites.insert((source.guid, 0), sprite) != Some(sprite) { self.frame_2d.sprite_binding_generation += 1; }
        Some((RenderTextureState { guid: Some(source.guid), requested_size: Some(requested), effective_size: Some(size),
            slot: Some(slot.into()), ..Default::default() }, sprite))
    }

    pub fn render_texture_view(&self, guid: AssetGuid) -> Option<wgpu::TextureView> {
        let entry = self.render_textures.entries.get(&guid)?;
        entry.targets.as_ref()?;
        Some(self.frame_2d.textures.as_ref()?.texture_view(entry.slot).clone())
    }

    #[cfg(all(feature = "assets", feature = "editor-gizmos"))]
    pub(crate) fn freeze_render_texture_bindings(&self) -> Option<BindlessTextureTable> {
        if self.render_textures.entries.is_empty() { return None; }
        let mut table = self.frame_2d.textures.as_ref()?.fork();
        let device = &self.gpu.device;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Frame Debugger RT snapshots") });
        for entry in self.render_textures.entries.values() {
            let Some(targets) = &entry.targets else { continue; };
            let size = targets.sampled.size();
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Frame Debugger frozen RT"), size, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format: FORMAT,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
            });
            encoder.copy_texture_to_texture(targets.sampled.as_image_copy(), texture.as_image_copy(), size);
            let view = texture.create_view(&Default::default());
            table.replace_external(entry.slot, texture, view);
        }
        me_gpu::submit_render_commands(&self.gpu.queue, Some(encoder.finish()));
        Some(table)
    }

    pub fn publish_render_texture(&mut self, guid: AssetGuid, name: &str, draws: Option<(&ExtractedScene, CanvasDraw<'_>)>) {
        let Some(entry) = self.render_textures.entries.get_mut(&guid) else { return; };
        if draws.is_none() && !entry.needs_clear { return; }
        let Some(targets) = entry.targets.clone() else { return; };
        let size = entry.size;
        let produced = draws.is_some();
        entry.needs_clear = produced;
        let label = format!("me-render-offscreen-rt:{name}");
        if let Some((scene, canvas)) = draws {
            #[cfg(all(feature = "assets", feature = "editor-gizmos"))]
            {
                self.render_textures.auxiliary = Some(AuxiliaryFrame { guid, name: name.into(), size, slot: entry.slot, has_depth: entry.has_depth,
                    scene: scene.clone(), primitives: canvas.primitives.to_vec(), glyphs: canvas.glyph_atlas.map(me_gpu::GlyphAtlas::read_handle) });
            }
            self.swap_auxiliary_render_caches();
            self.frame_2d.render_texture_label = Some(label.clone());
            self.render_frame_with_draws(scene, FrameTarget { color: &targets.color, depth: targets.depth.as_ref(), size, format: FORMAT }, canvas);
            self.frame_2d.render_texture_label = None;
            self.swap_auxiliary_render_caches();
        }
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(&label) });
        if !produced {
            let pass = format!("AuxCameraPass:{name}");
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(&pass), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &targets.color,
                    resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
        }
        encoder.copy_texture_to_texture(targets.attachment.as_image_copy(), targets.sampled.as_image_copy(), targets.attachment.size());
        me_gpu::submit_render_commands(&self.gpu.queue, Some(encoder.finish()));
    }

    pub(crate) fn swap_auxiliary_render_caches(&mut self) {
        std::mem::swap(&mut self.frame_2d.game_lightmap, &mut self.render_textures.lightmap);
        std::mem::swap(&mut self.bloom_pyramid, &mut self.render_textures.bloom);
        self.bind_group_cache.lock().unwrap().invalidate_bloom();
        std::mem::swap(&mut self.frame_2d.pixel_perfect, &mut self.render_textures.pixel_perfect);
        std::mem::swap(&mut self.frame_2d.world_masks, &mut self.render_textures.world_masks);
    }
}

//! Per-viewport Canvas paint packets and Sprite asset resolution for the editor compositor.

use crate::game_input::canvas_viewport;
use crate::state::EditorState;
use me_app::App;
use me_asset::{AssetMeta, CookCache, SpriteFilterMode, cook_sprite};
use me_base::AssetGuid;
use me_gpu::{GlyphAtlas, GpuDevice, OrderedQuad, QuadFilter};
use me_render::SceneRenderer;
use me_scene::UiImage;
use me_ui::{PaintOutput, TextEngine};
use me_ui_bridge::{CanvasRuntime, CanvasSprite};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub(crate) struct CanvasPreview {
    views: HashMap<u32, Vec<OrderedQuad>>,
    textures: HashMap<(Option<AssetGuid>, String), SpriteCacheEntry>,
    scene_runtime: CanvasRuntime,
    cook_cache: Option<CookCache>,
    project_root: PathBuf,
}

struct SpriteCacheEntry {
    path: PathBuf,
    stamp: (Option<SystemTime>, Option<SystemTime>),
    sprite: Option<(AssetGuid, CanvasSprite)>,
    asset_index_revision: u64,
}

impl CanvasPreview {
    pub(crate) fn quads(&self, view_id: u32) -> &[OrderedQuad] {
        self.views.get(&view_id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn prepare(&mut self, app: &mut App, state: &mut EditorState, paint: &PaintOutput, scenes: [Option<&mut crate::ViewportSceneSlot>; 2], resources: CanvasResources<'_>) {
        if self.project_root != state.project_root {
            self.project_root.clone_from(&state.project_root);
            self.textures.clear();
            self.cook_cache = None;
            state.missing_sprite_references.clear();
        }
        for quads in self.views.values_mut() { quads.clear(); }
        if let Some(preview) = paint.viewports.iter().find(|slot| slot.view_id == crate::sprite_importer::VIEW_ID)
            && let Some(path) = state.selected_asset.clone()
        {
            self.prepare_sprite_preview(state, resources.renderer, &path, [preview.rect.width.round(), preview.rect.height.round()]);
        }
        let mut references = Vec::new();
        for scene in scenes.iter().flatten().filter_map(|s| s.as_ref()) {
            references.extend(scene.0.sprites.iter().map(|s| (s.sprite_guid, s.sprite_path.clone())));
        }
        if !scenes.iter().flatten().any(|scene| scene.is_some()) { return; }
        references.extend(app.world.query::<&UiImage>().iter(&app.world).map(|image| (image.sprite_guid, image.sprite_path.clone())));
        references.sort_unstable_by(|a, b| a.1.cmp(&b.1));
        references.dedup();
        for (guid, path) in references {
            if guid.is_some() || !path.is_empty() {
                self.sync_sprite(state, resources.renderer, guid, path);
            }
        }
        for (index, slot) in scenes.into_iter().enumerate() {
            let Some((scene, width, height)) = slot.and_then(Option::as_mut) else { continue };
            for sprite in &mut scene.sprites {
                if let Some(entry) = self.textures.get(&(sprite.sprite_guid, sprite.sprite_path.clone())) {
                    sprite.missing_texture = entry.sprite.is_none();
                    if let Some((guid, _)) = entry.sprite {
                        sprite.sprite_guid = Some(guid);
                    }
                }
            }
            let id = [0, 2][index];
            if id == 0 && !state.scene_is_2d { continue; }
            let Some(view) = paint.viewports.iter().find(|slot| slot.view_id == id) else { continue };
            let viewport = canvas_viewport([view.rect.width, view.rect.height], [*width, *height]);
            let quads = self.views.entry(id).or_default();
            let resolve = |guid, path: &str| self.textures.get(&(guid, path.to_owned())).and_then(|entry| entry.sprite.map(|(_, sprite)| sprite));
            if id == 0 {
                let local = me_ui::UiRect { x: 0.0, y: 0.0, width: view.rect.width, height: view.rect.height };
                let (bounds, viewport) = crate::rect_tool::scene_canvas_viewport(state, local, [*width, *height]);
                self.scene_runtime.layout_frame(&mut app.world, viewport);
                self.scene_runtime.append_quads(&app.world, resources.gpu, resources.atlas, resources.text, resolve, quads);
                let offset = [bounds.x * *width as f32 / view.rect.width.max(1.0), bounds.y * *height as f32 / view.rect.height.max(1.0)];
                for quad in quads { quad.offset_screen(offset); }
            } else {
                app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                    runtime.layout_frame(world, viewport);
                    runtime.append_quads(world, resources.gpu, resources.atlas, resources.text, resolve, quads);
                });
            }
        }
    }

    fn prepare_sprite_preview(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, path: &Path, [width, height]: [f32; 2]) {
        let relative = state.rel_path(path);
        let guid = asset_meta(path).map(|meta| meta.guid);
        self.sync_sprite(state, renderer, guid, relative.clone());
        let Some((_, sprite)) = self.textures.get(&(guid, relative)).and_then(|entry| entry.sprite) else { return };
        let output = self.views.entry(crate::sprite_importer::VIEW_ID).or_default();
        for y in 0..(height as u32).div_ceil(12) {
            for x in 0..(width as u32).div_ceil(12) {
                let color = if (x + y) % 2 == 0 { [0.17, 0.18, 0.21, 1.0] } else { [0.22, 0.23, 0.26, 1.0] };
                output.push(OrderedQuad::solid([x as f32 * 12.0, y as f32 * 12.0, 12.0, 12.0], color, 0.0, None));
            }
        }
        let scale = ((width - 20.0).max(1.0) / sprite.size[0] as f32).min((height - 20.0).max(1.0) / sprite.size[1] as f32);
        let [w, h] = sprite.size.map(|px| px as f32 * scale);
        let [x, y] = [(width - w) * 0.5, (height - h) * 0.5];
        let settings = crate::sprite_importer::draft_settings(state, path);
        let filter = if settings.filter_mode == SpriteFilterMode::Nearest { QuadFilter::Nearest } else { QuadFilter::Linear };
        output.push(OrderedQuad::sprite([x, y, w, h], sprite.uv_rect, [1.0; 4], sprite.texture, filter, None));
        let pivot = [x + settings.pivot[0] * w, y + (1.0 - settings.pivot[1]) * h];
        for rect in [[pivot[0] - 7.0, pivot[1], 15.0, 1.0], [pivot[0], pivot[1] - 7.0, 1.0, 15.0]] {
            output.push(OrderedQuad::solid(rect, crate::theme_ext::pk::IC_CANVAS, 0.0, None));
        }
    }

    fn sync_sprite(&mut self, state: &mut EditorState, renderer: &mut SceneRenderer, guid: Option<AssetGuid>, path: String) {
        let key = (guid, path);
        if let Some(entry) = self.textures.get(&key) && entry.stamp == sprite_stamp(&entry.path)
            && (entry.sprite.is_some() || entry.asset_index_revision == state.asset_index_revision)
        {
            return;
        }
        let resolved = resolve_sprite_source(state, guid, &key.1);
        let sprite = resolved.as_deref().and_then(|resolved| self.load_sprite(state, renderer, key.0, resolved));
        let resolved = resolved.unwrap_or_else(|| state.project_root.join(&key.1));
        let stamp = sprite_stamp(&resolved);
        if sprite.is_some() {
            state.missing_sprite_references.remove(&key);
        } else if state.missing_sprite_references.insert(key.clone()) {
            let reference = sprite_reference_label(key.0, &key.1);
            let message = format!("Could not load Sprite reference: {reference}");
            tracing::warn!("{message}");
            state.log("WARN", message);
        }
        self.textures.insert(key, SpriteCacheEntry { path: resolved, stamp, sprite, asset_index_revision: state.asset_index_revision });
    }

    fn load_sprite(&mut self, state: &EditorState, renderer: &mut SceneRenderer, guid: Option<AssetGuid>, path: &Path) -> Option<(AssetGuid, CanvasSprite)> {
        let bytes = std::fs::read(path).ok()?;
        let meta = asset_meta(path);
        let guid = meta.as_ref().map(|meta| meta.guid).or(guid).unwrap_or_else(|| AssetGuid::from_hash(state.rel_path(path).as_bytes()));
        let settings = meta.and_then(|meta| meta.sprite_settings()).unwrap_or_default();
        if self.cook_cache.is_none() { self.cook_cache = CookCache::new(state.project_root.join("Library/Cache"), 1 << 30).ok(); }
        let cooked = cook_sprite(self.cook_cache.as_ref()?, &bytes, &settings).ok()?;
        let texture = renderer.upload_sprite_texture(guid, &cooked, settings);
        let filter = match settings.filter_mode { SpriteFilterMode::Nearest => QuadFilter::Nearest, SpriteFilterMode::Linear => QuadFilter::Linear };
        (texture != 0).then_some((guid, CanvasSprite { texture, size: [cooked.width, cooked.height], uv_rect: [0.0, 0.0, 1.0, 1.0], filter }))
    }
}

pub(crate) struct CanvasResources<'a> {
    pub gpu: &'a GpuDevice,
    pub renderer: &'a mut SceneRenderer,
    pub atlas: &'a mut GlyphAtlas,
    pub text: &'a mut TextEngine,
}

pub(crate) fn asset_meta(path: &Path) -> Option<AssetMeta> {
    ron::from_str(&std::fs::read_to_string(AssetMeta::sidecar_path(path)).ok()?).ok()
}

pub(crate) fn resolve_sprite_source(state: &EditorState, guid: Option<AssetGuid>, relative: &str) -> Option<PathBuf> {
    let path = state.project_root.join(relative);
    let exists = !relative.is_empty() && path.is_file();
    let Some(guid) = guid else { return exists.then_some(path) };
    let meta = exists.then(|| asset_meta(&path)).flatten();
    if meta.as_ref().is_some_and(|meta| meta.guid == guid) { return Some(path); }
    state.asset_index.iter().filter(|entry| crate::canvas_ops::image_asset(&entry.path))
        .find(|entry| asset_meta(&entry.path).is_some_and(|meta| meta.guid == guid) && entry.path.is_file())
        .map(|entry| entry.path.clone())
        .or_else(|| (exists && meta.is_none()).then_some(path))
}

pub(crate) fn sprite_preview_source(state: &EditorState, guid: Option<AssetGuid>, path: &str) -> Option<PathBuf> {
    if state.missing_sprite_references.contains(&(guid, path.to_owned())) { return None; }
    resolve_sprite_source(state, guid, path)
}

pub(crate) fn sprite_reference_label(guid: Option<AssetGuid>, path: &str) -> String {
    if path.is_empty() { guid.map_or_else(String::new, |guid| guid.to_string()) } else { path.to_owned() }
}

fn sprite_stamp(path: &Path) -> (Option<SystemTime>, Option<SystemTime>) {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    (modified(path), modified(&AssetMeta::sidecar_path(path)))
}

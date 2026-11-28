// Author: MiYu. Discover borrowed material texture paths and allocate only distinct cache keys.
use crate::ui::{UiAlphaTexture, UiControlRegion};
use mengine_assets::{
    load_environment_texture, load_sprite_import, load_texture_rgba8, split_sprite_reference,
    sprite_import_path, texture_dimensions,
};
use mengine_rhi::{
    prepare_material_texture_rgba8, FrameLighting, RenderObject, Renderer, UiBatchPlan, UiPrimitive,
};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

#[cfg(test)]
#[path = "texture_sync_tests.rs"]
mod sync_tests;
#[path = "ui_texture_retention.rs"]
mod ui_texture_retention;
use ui_texture_retention::{UiTextureUsage, ui_texture_evictions};
#[cfg(test)]
#[path = "ui_texture_retention_tests.rs"]
mod ui_texture_retention_tests;

const UI_MATERIAL_TEXTURE_GRACE_FRAMES: u64 = 120;
const MAX_CACHED_UI_MATERIAL_TEXTURES: usize = 128;
const MAX_SPRITE_CACHE_ENTRIES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureLoadFailure {
    pub key: String,
    pub path: PathBuf,
    pub error: String,
}

#[derive(Default)]
pub struct RuntimeTextureCache {
    project_root: Option<PathBuf>,
    attempted_ui: HashMap<String, FileStamp>,
    ui_usage: HashMap<String, UiTextureUsage>,
    ui_epoch: u64,
    retired_ui: Vec<String>,
    attempted_material: [HashMap<String, FileStamp>; 2],
    material_last_poll: Option<Instant>,
    attempted_ui_material: HashMap<String, FileStamp>,
    ui_material_last_used: HashMap<String, u64>,
    ui_material_epoch: u64,
    attempted_environment: HashMap<String, FileStamp>,
    sprite_regions: HashMap<String, CachedSpriteRegion>,
    alpha_sprites: HashMap<String, CachedAlphaSprite>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    length: Option<u64>,
}

#[derive(Clone, Debug)]
struct ResolvedSpriteRegion {
    texture: String,
    uv: [f32; 4],
}

#[derive(Clone, Debug)]
struct CachedSpriteRegion {
    texture_stamp: FileStamp,
    import_stamp: FileStamp,
    result: Result<ResolvedSpriteRegion, String>,
    reported: bool,
}

#[derive(Clone, Debug)]
struct ResolvedAlphaSprite {
    texture: Arc<UiAlphaTexture>,
    uv: [f32; 4],
}

#[derive(Clone, Debug)]
struct CachedAlphaSprite {
    texture_stamp: FileStamp,
    import_stamp: FileStamp,
    result: Result<ResolvedAlphaSprite, TextureLoadFailure>,
    reported: bool,
}

fn opaque_alpha_texture() -> Arc<UiAlphaTexture> {
    static TEXTURE: OnceLock<Arc<UiAlphaTexture>> = OnceLock::new();
    Arc::clone(TEXTURE.get_or_init(|| {
        Arc::new(UiAlphaTexture {
            width: 1,
            height: 1,
            alpha: Arc::from([255_u8]),
        })
    }))
}

impl RuntimeTextureCache {
    pub fn project_root(&self) -> Option<&Path> { self.project_root.as_deref() }
    pub fn new(project_root: Option<PathBuf>) -> Self {
        Self {
            project_root,
            attempted_ui: HashMap::new(),
            ui_usage: HashMap::new(),
            ui_epoch: 0,
            retired_ui: Vec::new(),
            attempted_material: Default::default(),
            material_last_poll: None,
            attempted_ui_material: HashMap::new(),
            ui_material_last_used: HashMap::new(),
            ui_material_epoch: 0,
            attempted_environment: HashMap::new(),
            sprite_regions: HashMap::new(),
            alpha_sprites: HashMap::new(),
        }
    }

    pub fn set_project_root(&mut self, project_root: Option<PathBuf>) {
        if self.project_root == project_root {
            return;
        }
        self.project_root = project_root;
        self.retired_ui.extend(std::mem::take(&mut self.ui_usage).into_keys());self.ui_epoch = 0;
        self.attempted_ui.clear();
        for variants in &mut self.attempted_material { variants.clear(); }
        self.material_last_poll = None;
        self.attempted_ui_material.clear();
        self.ui_material_last_used.clear();
        self.ui_material_epoch = 0;
        self.attempted_environment.clear();
        self.sprite_regions.clear();
        self.alpha_sprites.clear();
    }

    pub fn invalidate(&mut self, key: &str) {
        self.attempted_ui.remove(key);
        for variants in &mut self.attempted_material { variants.remove(key); }
        self.attempted_ui_material
            .retain(|attempt, _| attempt.split_once('\0').is_none_or(|(_, path)| path != key));
        self.ui_material_last_used
            .retain(|attempt, _| attempt.split_once('\0').is_none_or(|(_, path)| path != key));
        self.attempted_environment.remove(key);
        self.sprite_regions.clear();
        self.alpha_sprites.clear();
    }

    /// Populate CPU alpha planes used by Unity Image alpha hit testing.
    pub fn resolve_image_alpha_hit_tests(
        &mut self,
        controls: &mut [UiControlRegion],
    ) -> Vec<TextureLoadFailure> {
        let Some(root) = self.project_root.clone() else {
            return Vec::new();
        };
        let mut failures = Vec::new();
        for control in controls {
            let Some(filter) = control.image_alpha_hit_test.as_mut() else {
                continue;
            };
            let original = filter.sprite.trim().to_owned();
            if original.is_empty() || original.eq_ignore_ascii_case("white") {
                filter.texture_uv = [0.0, 0.0, 1.0, 1.0];
                filter.texture = Some(opaque_alpha_texture());
                continue;
            }
            let (texture_reference, _) = split_sprite_reference(&original);
            let texture_path = resolve_texture_path(&root, texture_reference);
            let import_path = texture_path.as_deref().map(sprite_import_path);
            let texture_stamp = texture_path.as_deref().map(file_stamp).unwrap_or_default();
            let import_stamp = import_path.as_deref().map(file_stamp).unwrap_or_default();
            let stale = self.alpha_sprites.get(&original).is_none_or(|cached| {
                cached.texture_stamp != texture_stamp || cached.import_stamp != import_stamp
            });
            if stale {
                if self.alpha_sprites.len() >= MAX_SPRITE_CACHE_ENTRIES
                    && !self.alpha_sprites.contains_key(&original)
                {
                    self.alpha_sprites.clear();
                }
                self.alpha_sprites.insert(
                    original.clone(),
                    CachedAlphaSprite {
                        texture_stamp,
                        import_stamp,
                        result: resolve_alpha_sprite(&root, &original),
                        reported: false,
                    },
                );
            }
            let Some(cached) = self.alpha_sprites.get_mut(&original) else {
                continue;
            };
            match &cached.result {
                Ok(resolved) => {
                    filter.texture_uv = resolved.uv;
                    filter.texture = Some(Arc::clone(&resolved.texture));
                }
                Err(failure) => {
                    // Unity treats unreadable texture alpha tests as valid raycasts. Keep that
                    // behavior while surfacing the diagnostic only once per unchanged asset.
                    filter.texture = None;
                    if !cached.reported {
                        cached.reported = true;
                        failures.push(failure.clone());
                    }
                }
            }
        }
        failures
    }

    /// Resolve `Assets/sheet.png#Slice` references before batching. Legacy texture paths pass through.
    pub fn resolve_sprite_regions(
        &mut self,
        primitives: &mut [UiPrimitive],
    ) -> Vec<TextureLoadFailure> {
        let Some(root) = self.project_root.clone() else {
            return Vec::new();
        };
        let mut failures = Vec::new();
        // Every slice of an atlas observes the same file revision for this frame.
        let mut stamps = HashMap::new();
        for primitive in primitives {
            let original = primitive.key.texture.trim().to_owned();
            let (texture_reference, slice) = split_sprite_reference(&original);
            let Some(slice) = slice else {
                continue;
            };
            let Some(texture_path) = resolve_texture_path(&root, texture_reference) else {
                failures.push(TextureLoadFailure {
                    key: original,
                    path: root.clone(),
                    error: "sprite texture must be a project-relative path without '..'".into(),
                });
                continue;
            };
            let import_path = sprite_import_path(&texture_path);
            let texture_stamp = *stamps.entry(texture_path.clone()).or_insert_with(|| file_stamp(&texture_path));
            let import_stamp = *stamps.entry(import_path.clone()).or_insert_with(|| file_stamp(&import_path));
            let stale = self.sprite_regions.get(&original).is_none_or(|cached| {
                cached.texture_stamp != texture_stamp || cached.import_stamp != import_stamp
            });
            if stale {
                let result = resolve_sprite_region(&texture_path, texture_reference, slice);
                if self.sprite_regions.len() >= MAX_SPRITE_CACHE_ENTRIES
                    && !self.sprite_regions.contains_key(&original)
                {
                    self.sprite_regions.clear();
                }
                self.sprite_regions.insert(
                    original.clone(),
                    CachedSpriteRegion {
                        texture_stamp,
                        import_stamp,
                        result,
                        reported: false,
                    },
                );
            }
            let Some(cached) = self.sprite_regions.get_mut(&original) else {
                continue;
            };
            match &cached.result {
                Ok(region) => {
                    primitive.uv = compose_uv(region.uv, primitive.uv);
                    if let Some(channels) = primitive.shader_channel_data.as_mut() {
                        for uv in &mut Arc::make_mut(channels).uv0 {
                            uv[0] = region.uv[0] + uv[0] * region.uv[2];
                            uv[1] = region.uv[1] + uv[1] * region.uv[3];
                        }
                    }
                    primitive.key.texture = region.texture.clone();
                }
                Err(error) if !cached.reported => {
                    cached.reported = true;
                    primitive.key.texture = texture_reference.replace('\\', "/");
                    failures.push(TextureLoadFailure {
                        key: original,
                        path: import_path,
                        error: error.clone(),
                    });
                }
                Err(_) => primitive.key.texture = texture_reference.replace('\\', "/"),
            }
        }
        failures
    }

    pub fn sync(&mut self, renderer: &mut Renderer, plan: &UiBatchPlan) -> Vec<TextureLoadFailure> {
        for key in self.retired_ui.drain(..) { renderer.remove_ui_texture(&key); }
        let Some(root) = self.project_root.as_deref() else {
            return Vec::new();
        };
        self.ui_epoch = self.ui_epoch.wrapping_add(1);
        let mut failures = Vec::new();
        let mut checked = HashSet::new();
        for batch in &plan.batches {
            let key = batch.key.texture.trim();
            if key.is_empty()
                || key.eq_ignore_ascii_case("white")
                || key.starts_with("mengine-font://")
                || key.starts_with("$scene-view:")
                || !checked.insert(key)
            {
                continue;
            }
            if let Some(used) = self.ui_usage.get_mut(key) { used.frame = self.ui_epoch; }
            else { self.ui_usage.insert(key.into(), UiTextureUsage {frame:self.ui_epoch,bytes:0}); }
            let Some(path) = resolve_texture_path(root, key) else {
                if should_attempt(&mut self.attempted_ui, key, FileStamp::default()) {
                    failures.push(TextureLoadFailure {
                        key: key.to_owned(),
                        path: root.to_owned(),
                        error: "texture key must be a project-relative path without '..'".into(),
                    });
                }
                continue;
            };
            if !should_attempt(&mut self.attempted_ui, key, file_stamp(&path)) {
                continue;
            }
            match load_texture_rgba8(&path) {
                Ok(texture) => {
                    if let Err(error) = renderer.upload_ui_texture_rgba8(
                        key,
                        texture.width,
                        texture.height,
                        &texture.pixels,
                    ) {
                        failures.push(TextureLoadFailure {
                            key: key.to_owned(),
                            path,
                            error: error.to_string(),
                        });
                    } else {
                        self.ui_usage.get_mut(key).expect("current UI texture tracked").bytes = u64::from(texture.width).saturating_mul(u64::from(texture.height)).saturating_mul(4);
                    }
                }
                Err(error) => failures.push(TextureLoadFailure {
                    key: key.to_owned(),
                    path,
                    error: error.to_string(),
                }),
            }
        }
        for key in ui_texture_evictions(&self.ui_usage, self.ui_epoch) {
            self.ui_usage.remove(&key);self.attempted_ui.remove(&key);renderer.remove_ui_texture(&key);
        }
        failures
    }

    /// Adopt already-uploaded material & environment texture stamps from another viewport sharing
    /// the exact same GPU device and project root so it never re-decodes textures from disk.
    pub fn adopt_loaded_state_from(&mut self, source: &Self) {
        if self.project_root != source.project_root {
            return;
        }
        for i in 0..2 {
            for (k, v) in &source.attempted_material[i] {
                self.attempted_material[i].insert(k.clone(), *v);
            }
        }
        for (k, v) in &source.attempted_environment {
            self.attempted_environment.insert(k.clone(), *v);
        }
        self.material_last_poll = Some(Instant::now());
    }

    pub fn sync_materials(&mut self, renderer: &mut Renderer, objects: &[RenderObject]) -> Vec<TextureLoadFailure> {
        self.sync_materials_iter(renderer, objects.iter())
    }

    pub fn sync_materials_iter<'a>(
        &mut self,
        renderer: &mut Renderer,
        objects: impl IntoIterator<Item = &'a RenderObject>,
    ) -> Vec<TextureLoadFailure> {
        self.sync_materials_with_progress(renderer, objects, |_, _, _| {})
    }

    /// Synchronize all referenced PBR material textures using multi-core parallel image decoding
    /// and mipmap generation, reporting progress per uploaded texture without evicting prior batches.
    pub fn sync_materials_with_progress<'a, F>(
        &mut self,
        renderer: &mut Renderer,
        objects: impl IntoIterator<Item = &'a RenderObject>,
        mut on_progress: F,
    ) -> Vec<TextureLoadFailure>
    where
        F: FnMut(usize, usize, &str),
    {
        let Some(root) = self.project_root.as_deref() else {
            return Vec::new();
        };
        let mut failures = Vec::new();
        let references = material_texture_references(objects);
        let poll = self.material_last_poll.is_none_or(|last| last.elapsed() >= Duration::from_millis(250));
        if poll { self.material_last_poll = Some(Instant::now()); }
        let stale_attempts = stale_material_texture_attempts(&self.attempted_material, &references);
        for (key, srgb) in stale_attempts {
            self.attempted_material[usize::from(srgb)].remove(&key);
            renderer.remove_material_texture_variant(&key, srgb);
        }

        let mut pending: Vec<(&str, bool, PathBuf)> = Vec::new();
        for (key, srgb) in references {
            let attempted = &mut self.attempted_material[usize::from(srgb)];
            if !poll && attempted.contains_key(key) { continue; }
            let Some(path) = resolve_project_asset_path(root, key) else {
                renderer.remove_material_texture_variant(key, srgb);
                if should_attempt(attempted, key, FileStamp::default()) {
                    failures.push(TextureLoadFailure {
                        key: key.to_owned(),
                        path: root.to_owned(),
                        error: "material texture must be a project-relative path without '..'"
                            .into(),
                    });
                }
                continue;
            };
            if !should_attempt(attempted, key, file_stamp(&path)) {
                continue;
            }
            pending.push((key, srgb, path));
        }

        let total = pending.len();
        if total == 0 {
            return failures;
        }

        let batch_size = 16usize;
        let mut completed = 0usize;
        for chunk in pending.chunks(batch_size) {
            let prepared_batch: Vec<_> = if chunk.len() > 1 {
                chunk
                    .par_iter()
                    .map(|&(key, srgb, ref path)| {
                        let prepared = load_texture_rgba8(path)
                            .map_err(|e| e.to_string())
                            .and_then(|tex| {
                                prepare_material_texture_rgba8(tex.width, tex.height, tex.pixels, srgb)
                                    .map_err(|e| e.to_string())
                            });
                        (key, srgb, path.clone(), prepared)
                    })
                    .collect()
            } else {
                chunk
                    .iter()
                    .map(|&(key, srgb, ref path)| {
                        let prepared = load_texture_rgba8(path)
                            .map_err(|e| e.to_string())
                            .and_then(|tex| {
                                prepare_material_texture_rgba8(tex.width, tex.height, tex.pixels, srgb)
                                    .map_err(|e| e.to_string())
                            });
                        (key, srgb, path.clone(), prepared)
                    })
                    .collect()
            };

            for (key, srgb, path, result) in prepared_batch {
                match result {
                    Ok(prepared) => {
                        if let Err(error) = renderer.upload_prepared_material_texture(key, prepared) {
                            renderer.remove_material_texture_variant(key, srgb);
                            failures.push(TextureLoadFailure {
                                key: key.to_owned(),
                                path,
                                error: error.to_string(),
                            });
                        }
                    }
                    Err(error) => {
                        renderer.remove_material_texture_variant(key, srgb);
                        failures.push(TextureLoadFailure {
                            key: key.to_owned(),
                            path,
                            error,
                        });
                    }
                }
                completed += 1;
                on_progress(completed, total, key);
            }
        }
        failures
    }

    pub fn sync_ui_materials(
        &mut self,
        renderer: &mut Renderer,
        plan: &UiBatchPlan,
    ) -> Vec<TextureLoadFailure> {
        let Some(root) = self.project_root.as_deref() else {
            return Vec::new();
        };
        self.ui_material_epoch = self.ui_material_epoch.wrapping_add(1);
        let mut failures = Vec::new();
        let references = ui_material_texture_references(plan);
        for (key, srgb) in references {
            let attempt = material_texture_attempt_key(&key, srgb);
            self.ui_material_last_used
                .insert(attempt.clone(), self.ui_material_epoch);
            let Some(path) = resolve_project_asset_path(root, &key) else {
                renderer.remove_ui_material_texture_variant(&key, srgb);
                if should_attempt(
                    &mut self.attempted_ui_material,
                    &attempt,
                    FileStamp::default(),
                ) {
                    failures.push(TextureLoadFailure {
                        key,
                        path: root.to_owned(),
                        error: "UI material texture must be a project-relative path without '..'"
                            .into(),
                    });
                }
                continue;
            };
            if !should_attempt(&mut self.attempted_ui_material, &attempt, file_stamp(&path)) {
                continue;
            }
            match load_texture_rgba8(&path) {
                Ok(texture) => {
                    if let Err(error) = renderer.upload_ui_material_texture_rgba8(
                        &key,
                        texture.width,
                        texture.height,
                        &texture.pixels,
                        srgb,
                    ) {
                        renderer.remove_ui_material_texture_variant(&key, srgb);
                        failures.push(TextureLoadFailure {
                            key,
                            path,
                            error: error.to_string(),
                        });
                    }
                }
                Err(error) => {
                    renderer.remove_ui_material_texture_variant(&key, srgb);
                    failures.push(TextureLoadFailure {
                        key,
                        path,
                        error: error.to_string(),
                    });
                }
            }
        }
        for attempt in ui_material_texture_evictions(
            &self.attempted_ui_material,
            &self.ui_material_last_used,
            self.ui_material_epoch,
        ) {
            self.attempted_ui_material.remove(&attempt);
            self.ui_material_last_used.remove(&attempt);
            if let Some((srgb, key)) = split_material_texture_attempt(&attempt) {
                renderer.remove_ui_material_texture_variant(key, srgb);
            }
        }
        failures
    }

    pub fn sync_environment(
        &mut self,
        renderer: &mut Renderer,
        lighting: &FrameLighting,
    ) -> Vec<TextureLoadFailure> {
        let key = lighting.environment.texture.trim();
        if key.is_empty() {
            return Vec::new();
        }
        let Some(root) = self.project_root.as_deref() else {
            return Vec::new();
        };
        let Some(path) = resolve_project_asset_path(root, key) else {
            if should_attempt(&mut self.attempted_environment, key, FileStamp::default()) {
                renderer.remove_environment_texture(key);
                return vec![TextureLoadFailure {
                    key: key.to_owned(),
                    path: root.to_owned(),
                    error: "environment texture must be a project-relative path without '..'"
                        .into(),
                }];
            }
            return Vec::new();
        };
        if !should_attempt(&mut self.attempted_environment, key, file_stamp(&path)) {
            return Vec::new();
        }
        match load_environment_texture(&path) {
            Ok(texture) => renderer
                .upload_environment_texture_rgba32f(
                    key,
                    texture.width,
                    texture.height,
                    &texture.pixels,
                )
                .err()
                .map(|error| {
                    renderer.remove_environment_texture(key);
                    TextureLoadFailure {
                        key: key.to_owned(),
                        path,
                        error: error.to_string(),
                    }
                })
                .into_iter()
                .collect(),
            Err(error) => {
                renderer.remove_environment_texture(key);
                vec![TextureLoadFailure {
                    key: key.to_owned(),
                    path,
                    error: error.to_string(),
                }]
            }
        }
    }
}

fn material_texture_references<'a>(objects: impl IntoIterator<Item = &'a RenderObject>) -> Vec<(&'a str, bool)> {
    let mut references = HashSet::new();
    for object in objects {
        let material = &object.material;
        references.extend(
            [
                (material.base_color_texture.trim(), true),
                (material.normal_texture.trim(), false),
                (material.metallic_roughness_texture.trim(), false),
                (material.occlusion_texture.trim(), false),
                (material.emissive_texture.trim(), true),
            ]
            .into_iter()
            .chain(
                material
                    .custom_textures
                    .iter()
                    .zip(material.custom_texture_srgb)
                    .map(|(key, srgb)| (key.trim(), srgb)),
            )
            .filter(|(key, _)| !key.is_empty() && !key.eq_ignore_ascii_case("white")),
        );
    }
    let mut references = references.into_iter().collect::<Vec<_>>();
    references.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    references
}

fn ui_material_texture_references(plan: &UiBatchPlan) -> Vec<(String, bool)> {
    let mut references = HashSet::new();
    for primitive in &plan.primitives {
        let Some(material) = primitive.render_material.as_deref() else {
            continue;
        };
        references.extend(
            material
                .custom_textures
                .iter()
                .zip(material.custom_texture_srgb)
                .map(|(key, srgb)| (key.trim(), srgb))
                .filter(|(key, _)| !key.is_empty() && !key.eq_ignore_ascii_case("white")),
        );
    }
    let mut references = references.into_iter().map(|(key, srgb)| (key.to_owned(), srgb)).collect::<Vec<_>>();
    references.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    references
}

fn material_texture_attempt_key(key: &str, srgb: bool) -> String {
    format!("{}\0{key}", if srgb { "srgb" } else { "linear" })
}

fn stale_material_texture_attempts(attempted: &[HashMap<String, FileStamp>; 2], references: &[(&str, bool)]) -> Vec<(String, bool)> {
    let mut stale = Vec::new();
    for (index, variants) in attempted.iter().enumerate() {
        let srgb = index != 0;
        for key in variants.keys() {
            if references.binary_search_by(|(path, color)| path.cmp(&key.as_str()).then(color.cmp(&srgb))).is_err() { stale.push((key.clone(), srgb)); }
        }
    }
    stale.sort_by(|left, right| left.1.cmp(&right.1).then(left.0.cmp(&right.0)));
    stale
}

fn ui_material_texture_evictions(
    attempted: &HashMap<String, FileStamp>,
    last_used: &HashMap<String, u64>,
    epoch: u64,
) -> Vec<String> {
    let mut evictions = attempted
        .keys()
        .filter(|attempt| {
            epoch.saturating_sub(last_used.get(*attempt).copied().unwrap_or(0))
                > UI_MATERIAL_TEXTURE_GRACE_FRAMES
        })
        .cloned()
        .collect::<HashSet<_>>();
    if attempted.len().saturating_sub(evictions.len()) > MAX_CACHED_UI_MATERIAL_TEXTURES {
        let mut oldest = attempted
            .keys()
            .filter(|attempt| !evictions.contains(*attempt))
            .filter_map(|attempt| {
                let used = last_used.get(attempt).copied().unwrap_or(0);
                (used != epoch).then_some((attempt.clone(), used))
            })
            .collect::<Vec<_>>();
        oldest.sort_by(|left, right| left.1.cmp(&right.1).then(left.0.cmp(&right.0)));
        oldest.truncate(
            attempted
                .len()
                .saturating_sub(evictions.len())
                .saturating_sub(MAX_CACHED_UI_MATERIAL_TEXTURES),
        );
        evictions.extend(oldest.into_iter().map(|(attempt, _)| attempt));
    }
    let mut evictions = evictions.into_iter().collect::<Vec<_>>();
    evictions.sort();
    evictions
}

fn split_material_texture_attempt(attempt: &str) -> Option<(bool, &str)> {
    let (color_space, key) = attempt.split_once('\0')?;
    match color_space {
        "srgb" => Some((true, key)),
        "linear" => Some((false, key)),
        _ => None,
    }
}

fn resolve_sprite_region(
    texture_path: &Path,
    texture_reference: &str,
    slice: &str,
) -> Result<ResolvedSpriteRegion, String> {
    let dimensions = texture_dimensions(texture_path).map_err(|error| error.to_string())?;
    let import = load_sprite_import(texture_path, dimensions).map_err(|error| error.to_string())?;
    let region = import.resolve(slice, dimensions).ok_or_else(|| {
        format!(
            "sprite slice '{slice}' is not defined in {}",
            sprite_import_path(texture_path).display()
        )
    })?;
    Ok(ResolvedSpriteRegion {
        texture: texture_reference.trim().replace('\\', "/"),
        uv: region.uv,
    })
}

fn resolve_alpha_sprite(
    project_root: &Path,
    original: &str,
) -> Result<ResolvedAlphaSprite, TextureLoadFailure> {
    let (texture_reference, slice) = split_sprite_reference(original);
    let texture_path = resolve_texture_path(project_root, texture_reference).ok_or_else(|| {
        TextureLoadFailure {
            key: original.to_owned(),
            path: project_root.to_owned(),
            error: "sprite texture must be a project-relative path without '..'".into(),
        }
    })?;
    let texture = load_texture_rgba8(&texture_path).map_err(|error| TextureLoadFailure {
        key: original.to_owned(),
        path: texture_path.clone(),
        error: error.to_string(),
    })?;
    let uv = if let Some(slice) = slice {
        let import_path = sprite_import_path(&texture_path);
        let import = load_sprite_import(&texture_path, [texture.width, texture.height]).map_err(
            |error| TextureLoadFailure {
                key: original.to_owned(),
                path: import_path.clone(),
                error: error.to_string(),
            },
        )?;
        import
            .resolve(slice, [texture.width, texture.height])
            .map(|region| region.uv)
            .ok_or_else(|| TextureLoadFailure {
                key: original.to_owned(),
                path: import_path,
                error: format!("sprite slice '{slice}' is not defined"),
            })?
    } else {
        [0.0, 0.0, 1.0, 1.0]
    };
    let alpha = texture
        .pixels
        .chunks_exact(4)
        .map(|pixel| pixel[3])
        .collect::<Vec<_>>();
    Ok(ResolvedAlphaSprite {
        texture: Arc::new(UiAlphaTexture {
            width: texture.width,
            height: texture.height,
            alpha: alpha.into(),
        }),
        uv,
    })
}

fn compose_uv(region: [f32; 4], authored: [f32; 4]) -> [f32; 4] {
    [
        region[0] + authored[0] * region[2],
        region[1] + authored[1] * region[3],
        authored[2] * region[2],
        authored[3] * region[3],
    ]
}

fn file_stamp(path: &Path) -> FileStamp {
    match mengine_platform::file_change_stamp(path) {
        Ok(metadata) => FileStamp {
            modified: metadata.modified,
            length: Some(metadata.length),
        },
        Err(_) => FileStamp::default(),
    }
}

fn should_attempt(cache: &mut HashMap<String, FileStamp>, key: &str, stamp: FileStamp) -> bool {
    if cache.get(key) == Some(&stamp) {
        return false;
    }
    cache.insert(key.to_owned(), stamp);
    true
}

pub fn resolve_project_asset_path(project_root: &Path, key: &str) -> Option<PathBuf> {
    let normalized = key.trim().replace('\\', "/");
    let relative = Path::new(&normalized);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    Some(project_root.join(relative))
}

pub fn resolve_texture_path(project_root: &Path, key: &str) -> Option<PathBuf> {
    resolve_project_asset_path(project_root, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use mengine_rhi::UiPrimitive;

    #[test]
    fn borrowed_frame_resources_include_main_and_embedded_views_and_preserve_texture_roles() {
        use crate::frame_compiler::CompiledFrame;
        use glam::{Vec3, Vec4};
        use mengine_rhi::{FrameCamera, RenderMaterial};
        let object = |material: RenderMaterial| RenderObject { mesh_key:"cube".into(), model:Mat4::IDENTITY, material: material.into(), cast_shadows:true, receive_shadows:true };
        let mut view = RenderMaterial { base_color_texture:" WHITE ".into(), ..Default::default() };
        view.custom_textures[0] = " Assets/Shared.png ".into(); view.custom_texture_srgb[0] = false;
        view.custom_textures[1] = "Assets/Portrait.png".into(); view.custom_texture_srgb[1] = true;
        let mut frame = CompiledFrame {
            profile_stages:Vec::new(), clear:Vec4::ZERO.into(), camera:FrameCamera { view:Mat4::IDENTITY, proj:Mat4::IDENTITY, position:Vec3::ZERO },
            objects:vec![object(RenderMaterial { base_color_texture:"Assets/Shared.png".into(), ..Default::default() })],
            lighting:FrameLighting::default(), ui:UiBatchPlan::build(Vec::new()), controls:Vec::new(), texture_failures:Vec::new(), font_failures:Vec::new(),
            has_authored_camera:true, scene_views:Vec::new(), view_resources:vec![object(view)],
        };
        let resources = frame.resource_objects_iter().collect::<Vec<_>>();
        assert!(std::ptr::eq(resources[0], &frame.objects[0]));
        assert!(std::ptr::eq(resources[1], &frame.view_resources[0]));
        assert_eq!(material_texture_references(frame.resource_objects_iter()), vec![("Assets/Portrait.png".into(),true),("Assets/Shared.png".into(),false),("Assets/Shared.png".into(),true)]);
        assert_eq!(material_texture_references(frame.resource_objects_iter()), material_texture_references(frame.resource_objects().as_ref()));
        frame.objects.clear();
        assert_eq!(material_texture_references(frame.resource_objects_iter()), vec![("Assets/Portrait.png".into(),true),("Assets/Shared.png".into(),false)]);
    }

    #[test]
    fn material_texture_usage_deduplicates_roles_without_merging_color_spaces() {
        let mut material = mengine_rhi::RenderMaterial {
            base_color_texture: "Assets/Shared.png".into(),
            normal_texture: "Assets/Shared.png".into(),
            emissive_texture: "white".into(),
            ..Default::default()
        };
        material.custom_textures[0] = "Assets/Shared.png".into();
        material.custom_texture_srgb[0] = true;
        let object = RenderObject {
            mesh_key: "cube".into(),
            model: Mat4::IDENTITY,
            material: material.into(),
            cast_shadows: true,
            receive_shadows: true,
        };
        assert_eq!(
            material_texture_references(&[object]),
            vec![
                ("Assets/Shared.png".into(), false),
                ("Assets/Shared.png".into(), true)
            ]
        );
        assert_eq!(
            split_material_texture_attempt("srgb\0Assets/Shared.png"),
            Some((true, "Assets/Shared.png"))
        );
        assert_eq!(
            split_material_texture_attempt("linear\0Assets/Shared.png"),
            Some((false, "Assets/Shared.png"))
        );
        let attempted = [HashMap::from([("Assets/Shared.png".into(), FileStamp::default())]), HashMap::from([("Assets/Shared.png".into(), FileStamp::default())])];
        assert_eq!(stale_material_texture_attempts(&attempted, &[("Assets/Shared.png", true)]), vec![("Assets/Shared.png".into(), false)]);
    }

    #[test]
    fn ui_material_texture_usage_reads_resolved_primitive_payloads() {
        let mut first = UiPrimitive::solid([0.0; 4], [1.0; 4]);
        let mut material = mengine_rhi::UiRenderMaterial::default();
        material.custom_textures[0] = "Assets/UI/detail.png".into();
        material.custom_texture_srgb[0] = true;
        material.custom_textures[1] = "Assets/UI/mask.png".into();
        first.render_material = Some(Arc::new(material));
        let plan = UiBatchPlan::build(vec![first]);
        assert_eq!(
            ui_material_texture_references(&plan),
            vec![
                ("Assets/UI/detail.png".into(), true),
                ("Assets/UI/mask.png".into(), false),
            ]
        );
    }

    #[test]
    fn sparse_ui_material_textures_stay_warm_but_the_cache_is_bounded() {
        let first = material_texture_attempt_key("Assets/UI/first.png", false);
        let attempted = HashMap::from([(first.clone(), FileStamp::default())]);
        let last_used = HashMap::from([(first.clone(), 7)]);
        assert!(ui_material_texture_evictions(
            &attempted,
            &last_used,
            7 + UI_MATERIAL_TEXTURE_GRACE_FRAMES,
        )
        .is_empty());
        assert_eq!(
            ui_material_texture_evictions(
                &attempted,
                &last_used,
                8 + UI_MATERIAL_TEXTURE_GRACE_FRAMES,
            ),
            vec![first]
        );

        let attempted = (0..MAX_CACHED_UI_MATERIAL_TEXTURES + 2)
            .map(|index| {
                (
                    format!("linear\0Assets/UI/{index}.png"),
                    FileStamp::default(),
                )
            })
            .collect::<HashMap<_, _>>();
        let last_used = attempted
            .keys()
            .map(|key| {
                (
                    key.clone(),
                    MAX_CACHED_UI_MATERIAL_TEXTURES as u64 + 1,
                )
            })
            .collect::<HashMap<_, _>>();
        assert_eq!(
            ui_material_texture_evictions(
                &attempted,
                &last_used,
                MAX_CACHED_UI_MATERIAL_TEXTURES as u64 + 2,
            )
            .len(),
            2
        );
    }

    #[test]
    fn resolves_assets_relative_to_project_root() {
        let root = Path::new("C:/Games/Demo");
        assert_eq!(
            resolve_texture_path(root, r"Assets\Textures\icon.png"),
            Some(root.join("Assets/Textures/icon.png"))
        );
    }

    #[test]
    fn rejects_absolute_and_parent_traversal_texture_keys() {
        let root = Path::new("C:/Games/Demo");
        assert_eq!(resolve_texture_path(root, "../secret.png"), None);
        assert_eq!(resolve_texture_path(root, "C:/secret.png"), None);
        assert_eq!(resolve_texture_path(root, "/secret.png"), None);
    }

    #[test]
    fn attempts_again_only_after_a_texture_file_stamp_changes() {
        let mut attempts = HashMap::new();
        let initial = FileStamp {
            modified: None,
            length: Some(4),
        };
        assert!(should_attempt(&mut attempts, "texture", initial));
        assert!(!should_attempt(&mut attempts, "texture", initial));
        assert!(should_attempt(
            &mut attempts,
            "texture",
            FileStamp {
                length: Some(8),
                ..initial
            }
        ));
    }

    #[test]
    fn sprite_subresources_compose_uvs_and_share_the_base_texture_batch_key() {
        let root =
            std::env::temp_dir().join(format!("mengine-sprite-region-{}", uuid::Uuid::new_v4()));
        let texture = root.join("Assets/Sprites/sheet.png");
        std::fs::create_dir_all(texture.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 255, 255, 255]))
            .save(&texture)
            .unwrap();
        std::fs::write(
            mengine_assets::sprite_import_path(&texture),
            r#"{
                "version":1,"mode":"multiple","pixels_per_unit":16,
                "slices":[{"name":"Right","rect":[2,0,2,2],"pivot":[0.5,0.5]}]
            }"#,
        )
        .unwrap();

        let mut primitive = UiPrimitive::solid([0.0; 4], [1.0; 4]);
        primitive.key.texture = "Assets/Sprites/sheet.png#Right".into();
        primitive.uv = [1.0, 0.0, -1.0, 1.0];
        let mut channels = mengine_rhi::UiShaderChannelData::default();
        channels.uv0[0] = [1.0, 0.0, 0.0, 0.0];
        channels.uv0[1] = [0.0, 0.0, 0.0, 0.0];
        channels.uv1[0] = [2.0, 3.0, 4.0, 1.0];
        primitive.shader_channel_data = Some(Arc::new(channels));
        let mut cache = RuntimeTextureCache::new(Some(root.clone()));
        let failures = cache.resolve_sprite_regions(std::slice::from_mut(&mut primitive));
        assert!(failures.is_empty());
        assert_eq!(primitive.key.texture, "Assets/Sprites/sheet.png");
        assert_eq!(primitive.uv, [1.0, 0.0, -0.5, 1.0]);
        let streams = primitive.shader_channel_data.as_ref().unwrap();
        assert_eq!(streams.uv0[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(streams.uv0[1], [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(streams.uv1[0], [2.0, 3.0, 4.0, 1.0]);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_sprite_slice_is_reported_once_for_an_unchanged_import() {
        let root = std::env::temp_dir().join(format!(
            "mengine-missing-sprite-region-{}",
            uuid::Uuid::new_v4()
        ));
        let texture = root.join("Assets/sheet.png");
        std::fs::create_dir_all(texture.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]))
            .save(&texture)
            .unwrap();
        let mut primitive = UiPrimitive::solid([0.0; 4], [1.0; 4]);
        primitive.key.texture = "Assets/sheet.png#Missing".into();
        let mut cache = RuntimeTextureCache::new(Some(root.clone()));
        assert_eq!(
            cache
                .resolve_sprite_regions(std::slice::from_mut(&mut primitive))
                .len(),
            1
        );
        assert!(cache
            .resolve_sprite_regions(std::slice::from_mut(&mut primitive))
            .is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    fn alpha_control(sprite: &str) -> UiControlRegion {
        UiControlRegion {
            entity: mengine_core::Entity::new(1, 1),
            rect: crate::ui::UiRect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            },
            raycast_padding: [0.0; 4],
            clip: mengine_rhi::UiClipRect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            rotation_radians: 0.0,
            pivot: [0.5, 0.5],
            corners: None,
            raycast_corners: None,
            corner_inverse_w: None,
            ignore_reversed_graphics: true,
            blocking_objects: crate::ui_raycast::BlockingObjects::None,
            blocking_mask: -1,
            raycast_plane: None,
            raycast_camera: None,
            mask_regions: [None; 8],
            image_alpha_hit_test: Some(crate::ui::UiImageAlphaHitTest {
                threshold: 0.5,
                sprite: sprite.into(),
                image_type: "Simple".into(),
                source_size: [2.0, 1.0],
                source_border: [0.0; 4],
                destination_border: [0.0; 4],
                destination_size: [100.0, 100.0],
                pixel_scale: 1.0,
                fill_center: true,
                texture_uv: [0.0, 0.0, 1.0, 1.0],
                texture: None,
            }),
            kind: crate::ui::UiControlKind::Blocker,
            callback: serde_json::Value::Null,
        }
    }

    #[test]
    fn alpha_hit_test_cache_resolves_sprite_slices_and_shares_cpu_pixels() {
        let root = std::env::temp_dir().join(format!(
            "mengine-alpha-hit-test-sprite-{}",
            uuid::Uuid::new_v4()
        ));
        let texture = root.join("Assets/sheet.png");
        std::fs::create_dir_all(texture.parent().unwrap()).unwrap();
        image::RgbaImage::from_raw(
            4,
            1,
            vec![
                255, 255, 255, 0, 255, 255, 255, 64, 255, 255, 255, 128, 255, 255, 255, 255,
            ],
        )
        .unwrap()
        .save(&texture)
        .unwrap();
        std::fs::write(
            mengine_assets::sprite_import_path(&texture),
            r#"{
                "version":1,"mode":"multiple","pixels_per_unit":16,
                "slices":[{"name":"Right","rect":[2,0,2,1],"pivot":[0.5,0.5]}]
            }"#,
        )
        .unwrap();
        let mut controls = [
            alpha_control("Assets/sheet.png#Right"),
            alpha_control("Assets/sheet.png#Right"),
        ];
        let mut cache = RuntimeTextureCache::new(Some(root.clone()));
        assert!(cache
            .resolve_image_alpha_hit_tests(&mut controls)
            .is_empty());
        let first = controls[0].image_alpha_hit_test.as_ref().unwrap();
        let second = controls[1].image_alpha_hit_test.as_ref().unwrap();
        assert_eq!(first.texture_uv, [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(
            first.texture.as_ref().unwrap().alpha.as_ref(),
            [0, 64, 128, 255]
        );
        assert!(Arc::ptr_eq(
            first.texture.as_ref().unwrap(),
            second.texture.as_ref().unwrap()
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreadable_alpha_hit_test_sprite_reports_once_and_fails_open() {
        let root = std::env::temp_dir().join(format!(
            "mengine-alpha-hit-test-missing-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut control = alpha_control("Assets/missing.png");
        let mut cache = RuntimeTextureCache::new(Some(root.clone()));
        assert_eq!(
            cache
                .resolve_image_alpha_hit_tests(std::slice::from_mut(&mut control))
                .len(),
            1
        );
        assert!(control.contains(50.0, 50.0));
        assert!(cache
            .resolve_image_alpha_hit_tests(std::slice::from_mut(&mut control))
            .is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}

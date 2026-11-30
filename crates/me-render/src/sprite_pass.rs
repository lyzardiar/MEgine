//! Extract ECS sprites and build painter-ordered world-space quads.

use me_asset::{SpriteFilterMode, SpriteImportSettings};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_gpu::{OrderedQuad, QuadFilter};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteRenderer {
    pub enabled: bool,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        Self { enabled: true, sprite_guid: None, sprite_path: String::new(), color: [1.0; 4],
            flip_x: false, flip_y: false, sorting_layer: "Default".into(), order_in_layer: 0 }
    }
}

pub type SpriteSortKey = (i32, i32, i32, u32);

#[derive(Clone, Debug)]
pub struct ExtractedSprite {
    pub entity: Entity,
    pub sort_key: SpriteSortKey,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    /// The host tried to resolve the source and could not use it, even if an old GPU slot is still cached.
    pub missing_texture: bool,
    pub model: Mat4,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
}

fn sorting_layer_rank(layer: &str) -> i32 {
    match layer {
        "Background" => -100,
        "Default" => 0,
        "Gameplay" => 100,
        "Foreground" => 200,
        "Overlay2D" => 300,
        unknown => {
            static WARNED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
            let mut warned = WARNED.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
            if !warned.contains(unknown) {
                warned.insert(unknown.to_owned());
                drop(warned);
                tracing::warn!(sorting_layer = unknown, "unknown sprite sorting layer; using Default");
            }
            0
        }
    }
}

pub(crate) type SpriteQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteRenderer, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

pub(crate) fn extract_sprites(out: &mut Vec<ExtractedSprite>, sprites: &SpriteQuery, hierarchy: &SceneHierarchy) {
    out.clear();
    for (entity, sprite, transform, order) in sprites {
        if !sprite.enabled || !hierarchy.is_active(entity) { continue; }
        let model = transform.to_mat4();
        if !model.is_finite() { continue; }
        let sort_key = (sorting_layer_rank(&sprite.sorting_layer), sprite.order_in_layer,
            (model.w_axis.z * 10_000.0).round() as i32, order.map_or(entity.index_u32(), |index| index.0));
        out.push(ExtractedSprite { entity, sort_key, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path.clone(), missing_texture: false,
            model, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y });
    }
    out.sort_by_key(|sprite| sprite.sort_key);
}

pub(crate) struct SpriteTexture {
    pub(crate) slot: u16,
    pub(crate) size: [u32; 2],
    pub(crate) settings: SpriteImportSettings,
}

pub(crate) fn sprite_filter(mode: SpriteFilterMode) -> QuadFilter {
    match mode {
        SpriteFilterMode::Linear => QuadFilter::Linear,
        SpriteFilterMode::Nearest => QuadFilter::Nearest,
    }
}

pub(crate) fn build_sprite_quads(sprites: &[ExtractedSprite], textures: &HashMap<AssetGuid, SpriteTexture>, quads: &mut Vec<OrderedQuad>) {
    quads.clear();
    quads.extend(sprites.iter().map(|sprite| {
        let texture = sprite.sprite_guid.filter(|_| !sprite.missing_texture).and_then(|guid| textures.get(&guid));
        let ([w, h], [px, py], slot, filter) = texture.map_or(([1.0; 2], [0.5; 2], 0, QuadFilter::Linear), |tex| {
            let ppu = tex.settings.pixels_per_unit.max(1.0);
            (tex.size.map(|px| px as f32 / ppu), tex.settings.pivot.map(|p| p.clamp(0.0, 1.0)), tex.slot, sprite_filter(tex.settings.filter_mode))
        });
        let origin = sprite.model.transform_point3(Vec3::new(-px * w, (1.0 - py) * h, 0.0));
        let axes = [sprite.model.transform_vector3(Vec3::new(w, 0.0, 0.0)), sprite.model.transform_vector3(Vec3::new(0.0, -h, 0.0))];
        if texture.is_none() && (sprite.sprite_guid.is_some() || !sprite.sprite_path.is_empty()) {
            return OrderedQuad::world_missing_sprite(origin.to_array(), axes.map(|axis| axis.to_array()));
        }
        let u = if sprite.flip_x { [1.0, 0.0] } else { [0.0, 1.0] };
        let v = if sprite.flip_y { [1.0, 0.0] } else { [0.0, 1.0] };
        OrderedQuad::world_sprite(origin.to_array(), axes.map(|axis| axis.to_array()), [u[0], v[0], u[1], v[1]], sprite.color, slot, filter)
    }));
}

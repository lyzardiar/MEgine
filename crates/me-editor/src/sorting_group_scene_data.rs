//! Shared world draw paths and geometry for the Scene sorting guides.

use crate::state::EditorState;
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, ParentEntity, World, WorldTransform, tilemap::{CellCoord, Tilemap, layer_grid_geometry}};
use me_render::{World2dOrder, World2dDrawKind, ExtractedScene, ExtractedSprite, SORTING_LAYERS_2D, SortingGroup, SpriteTexture, World2dSortStep, World2dStepKind, particle_2d_frame::ExtractedParticles2D};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds { pub min: Vec2, pub max: Vec2 }

impl Bounds {
    pub(super) fn from_corners(corners: [Vec3; 4]) -> Option<Self> {
        if !corners.iter().all(|p| p.is_finite()) { return None; }
        let points = corners.map(Vec3::truncate);
        let min = points.into_iter().reduce(Vec2::min)?;
        let max = points.into_iter().reduce(Vec2::max)?;
        max.cmpgt(min).all().then_some(Self { min, max })
    }

    fn merge(self, other: Self) -> Self { Self { min: self.min.min(other.min), max: self.max.max(other.max) } }
}

pub(super) struct Slot {
    pub entity: Entity,
    pub step: World2dSortStep,
    pub caption: String,
    pub is_self: bool,
}

#[derive(Default)]
pub(super) struct Scope {
    pub bounds: Option<Bounds>,
    pub escaped: Vec<Entity>,
    pub slots: Vec<Slot>,
}

fn ancestors(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    let mut seen = HashSet::from([entity]);
    let mut next = world.get::<ParentEntity>(entity).map(|parent| parent.0);
    std::iter::from_fn(move || {
        let entity = next.filter(|&entity| seen.insert(entity))?;
        next = world.get::<ParentEntity>(entity).map(|parent| parent.0);
        Some(entity)
    })
}

pub(super) fn parent_group(world: &World, entity: Entity, enabled_only: bool) -> Option<Entity> {
    ancestors(world, entity).find(|&ancestor| world.get::<SortingGroup>(ancestor).is_some_and(|group| !enabled_only || group.enabled))
}

pub(super) fn display_group(world: &World, entity: Entity) -> Option<Entity> {
    world.get::<SortingGroup>(entity).map(|_| entity).or_else(|| parent_group(world, entity, false))
}

pub(super) fn visible(app: &App, state: &EditorState, entity: Entity) -> bool {
    let world = &app.world;
    if world.get_entity(entity).is_err() || state.hidden_entities.contains(&entity.to_bits()) { return false; }
    let mut cursor = Some(entity);
    let mut seen = HashSet::new();
    while let Some(e) = cursor {
        if !seen.insert(e) || world.get::<me_ecs::SceneActive>(e).is_some_and(|active| !active.0) { return false; }
        cursor = world.get::<ParentEntity>(e).map(|parent| parent.0);
    }
    true
}

pub(super) fn selectable(app: &App, state: &EditorState, entity: Entity) -> bool {
    visible(app, state, entity) && !state.locked_entities.contains(&entity.to_bits())
}

pub(super) fn name(world: &World, entity: Entity) -> &str { world.get::<me_scene::SceneName>(entity).map_or("Entity", |name| &name.0) }

pub(super) fn origin(world: &World, entity: Entity) -> Option<Vec3> {
    let model = world.get::<WorldTransform>(entity)?.to_mat4();
    model.is_finite().then_some(model.w_axis.truncate())
}

pub(super) fn known_layer(name: &str) -> bool { name.trim().is_empty() || SORTING_LAYERS_2D.iter().any(|(layer, _)| *layer == name) }

pub(super) fn group_slot(world: &World, entity: Entity) -> String {
    let group = world.get::<SortingGroup>(entity).unwrap();
    let layer = if group.sorting_layer.trim().is_empty() { "Default" } else { &group.sorting_layer };
    format!("{layer}:{}", group.order_in_layer)
}

fn layer_slot(step: World2dSortStep) -> String {
    let layer = SORTING_LAYERS_2D.iter().find(|(_, rank)| *rank == step.key.0).map_or("Default", |(layer, _)| *layer);
    format!("{layer}:{}", step.key.1)
}

fn sprite_local(state: &EditorState, sprite: &ExtractedSprite) -> [Vec2; 2] {
    if let Some(sample) = state.sorting_scene.samples.get(sprite) {
        return sample.texture.local_bounds(sprite.draw_mode, sprite.size);
    }
    if sprite.sprite_guid.is_none() && sprite.sprite_path.is_empty() {
        return SpriteTexture { pixels_per_unit: 1.0, ..Default::default() }.local_bounds(sprite.draw_mode, sprite.size);
    }
    let region = (!sprite.missing_texture).then(|| {
        let path = crate::canvas_preview::sprite_preview_source_slice(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)?;
        let (w, h) = image::image_dimensions(&path).ok()?;
        let settings = crate::canvas_preview::asset_meta(&path).and_then(|meta| meta.sprite_settings()).unwrap_or_default();
        settings.region([w, h], sprite.sprite_slice_id).ok()
    }).flatten();
    let texture = region.map_or_else(|| SpriteTexture { texture: 0, texture_size: [1; 2], rect_px: [0, 0, 1, 1], pixels_per_unit: 1.0,
        pivot: [0.5; 2], border: [0.0; 4], filter: me_gpu::QuadFilter::Linear }, |region| SpriteTexture { texture: 0, texture_size: [1; 2],
        rect_px: region.rect_px, pixels_per_unit: region.pixels_per_unit, pivot: region.pivot, border: [0.0; 4], filter: me_gpu::QuadFilter::Linear });
    texture.local_bounds(sprite.draw_mode, sprite.size)
}

fn sprite_bounds(state: &EditorState, sprite: &ExtractedSprite) -> Option<Bounds> {
    let [min, max] = sprite_local(state, sprite);
    if !max.cmpgt(min).all() { return None; }
    let corners = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)].map(|p| sprite.model.transform_point3(p.extend(0.0)));
    Bounds::from_corners(corners)
}

fn sprite_hit(state: &EditorState, sprite: &ExtractedSprite, point: Vec2) -> bool {
    let model = sprite.model;
    let [x, y] = [model.x_axis.truncate().truncate(), model.y_axis.truncate().truncate()];
    let delta = point - model.w_axis.truncate().truncate();
    let det = x.perp_dot(y);
    if !det.is_finite() || det == 0.0 { return false; }
    let local = Vec2::new(delta.perp_dot(y), x.perp_dot(delta)) / det;
    let [min, max] = sprite_local(state, sprite);
    let size = max - min;
    let p = Vec2::new(local.x - min.x, max.y - local.y);
    if !size.is_finite() || !p.cmpge(Vec2::ZERO).all() || !p.cmplt(size).all() { return false; }
    let sample = state.sorting_scene.samples.get(sprite);
    // The renderer draws its missing-asset checker independently of the tint.
    let missing = sprite.missing_texture || sample.is_none()
        && (sprite.sprite_guid.is_some() || !sprite.sprite_path.is_empty() || sprite.sprite_slice_id != 0);
    if missing { return true; }
    sprite.color[3].is_finite() && sprite.color[3] > 0.0
        && sample.is_none_or(|sample| sprite.skin.is_some() || sample.covers(sprite, p, size))
}

fn sprites(app: &App) -> Option<&[ExtractedSprite]> {
    app.world.get_resource::<ExtractedScene>()?;
    Some(&me_render::AuthoritativeScene::get(&app.world).sprites)
}

pub(crate) fn pick_sprite(app: &App, state: &EditorState, point: Vec2) -> Option<Entity> {
    if !point.is_finite() { return None; }
    sprites(app)?.iter().rev().find(|sprite| {
        sprite_hit(state, sprite, point) && selectable(app, state, sprite.entity)
            && app.world.get::<me_render::SpriteRenderer>(sprite.entity).is_none_or(|renderer| renderer.enabled)
    }).map(|sprite| sprite.entity)
}

/// A selected Sprite must not capture a Rect move through a transparent hole.
/// Keep resize handles and pre-extraction authoring available.
pub(crate) fn selected_sprite_contains(app: &App, state: &EditorState, entity: Entity, point: Vec2) -> bool {
    sprites(app).and_then(|sprites| sprites.iter().find(|s| s.entity == entity))
        .is_none_or(|sprite| sprite_hit(state, sprite, point))
}

fn tilemap_bounds(world: &World, entity: Entity) -> Option<Bounds> {
    let map = world.get::<Tilemap>(entity)?;
    let grid = layer_grid_geometry(world, entity).ok()?;
    map.chunks().flat_map(|(coord, chunk)| chunk.cells().filter_map(move |(index, _)| CellCoord::from_chunk_index(coord, index)))
        .filter_map(|cell| Bounds::from_corners(grid.cell_world_corners(cell)?)).reduce(Bounds::merge)
}

fn particle_bounds(quads: &[me_vfx::ParticleQuad2D]) -> Option<Bounds> {
    quads.iter().filter_map(|quad| {
        let x = quad.edge_x * 0.5;
        let y = quad.edge_y * 0.5;
        Bounds::from_corners([quad.center - x - y, quad.center + x - y, quad.center + x + y, quad.center - x + y])
    }).reduce(Bounds::merge)
}

pub(super) fn authored_slot(world: &World, group: Entity, leaf: Entity, step: World2dSortStep, disabled: bool, path: &[World2dSortStep]) -> Option<World2dSortStep> {
    if !disabled {
        let index = path.iter().position(|s| s.kind == World2dStepKind::Group && s.entity_bits == group.to_bits())?;
        return path.get(index + 1).copied();
    }
    // The disabled ancestor is absent from the render path. Read its local contents
    // by ancestry and take the immediate effective step inside its subtree.
    let mut next = step;
    for parent in std::iter::once(leaf).chain(ancestors(world, leaf)) {
        if parent == group { return Some(next); }
        if let Some(group) = world.get::<SortingGroup>(parent).filter(|g| g.enabled) {
            if group.sort_at_root { return None; }
            if let Some(group_step) = path.iter().find(|s| s.kind == World2dStepKind::Group && s.entity_bits == parent.to_bits()) {
                next = *group_step;
            }
        }
    }
    None
}

pub(super) fn scope(app: &App, state: &EditorState, group: Entity) -> Scope {
    let world = &app.world;
    let Some(component) = world.get::<SortingGroup>(group) else { return Scope::default(); };
    let mut out = Scope::default();
    let mut slots = BTreeMap::new();
    let mut add = |entity: Entity, path: &[World2dSortStep], geometry: &dyn Fn() -> Option<Bounds>| {
        if !visible(app, state, entity) { return; }
        let Some(&leaf) = path.last() else { return; };
        let Some(step) = authored_slot(world, group, entity, leaf, !component.enabled, path) else { return; };
        let Some(bounds) = geometry() else { return; };
        out.bounds = Some(out.bounds.map_or(bounds, |old| old.merge(bounds)));
        let Some(target) = Entity::try_from_bits(step.entity_bits) else { return; };
        slots.entry(step).or_insert_with(|| Slot { entity: target, step, caption: layer_slot(step), is_self: target == group });
    };
    if let Some(scene) = world.get_resource::<ExtractedScene>() {
        for sprite in &scene.sprites {
            add(sprite.entity, &scene.sorting_groups_2d.path(World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite)).collect::<Vec<_>>(), &|| sprite_bounds(state, sprite));
        }
        for layer in scene.tilemaps.layers.iter().filter(|layer| layer.visible && layer.issue.is_none()
            && layer.grid_entity.is_none_or(|grid| !state.hidden_entities.contains(&grid.to_bits()))) {
            add(layer.entity, &scene.sorting_groups_2d.path(World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap)).collect::<Vec<_>>(), &|| tilemap_bounds(world, layer.entity));
        }
    }
    if state.is_playing && let Some(scene) = world.get_resource::<ExtractedScene>() && let Some(particles) = world.get_resource::<ExtractedParticles2D>() {
        for emitter in particles.emitters() {
            add(emitter.stats.entity, &scene.sorting_groups_2d.path(emitter.order).collect::<Vec<_>>(), &|| particle_bounds(&emitter.quads));
        }
    }
    if let Some(preview) = crate::particle_preview::scene_quads(state, app, 0)
        && display_group(world, preview.entity) == Some(group) && visible(app, state, preview.entity)
        && let Some(bounds) = particle_bounds(preview.quads)
    {
        let step = World2dSortStep { key: preview.order.key, entity_bits: preview.entity.to_bits(), kind: World2dStepKind::Particle };
        out.bounds = Some(out.bounds.map_or(bounds, |old| old.merge(bounds)));
        slots.entry(step).or_insert_with(|| Slot { entity: preview.entity, step, caption: layer_slot(step), is_self: preview.entity == group });
    }
    out.slots = slots.into_values().collect();
    // A barrier stops the selected scope even when an escaped container has no draw items.
    out.escaped = world.iter_entities().filter_map(|entity| entity.contains::<SortingGroup>().then(|| entity.id())).filter(|&entity| {
            entity != group && visible(app, state, entity) && world.get::<SortingGroup>(entity).is_some_and(|g| g.enabled && g.sort_at_root)
                && ancestors(world, entity).find(|&e| e == group || world.get::<SortingGroup>(e).is_some_and(|g| g.enabled && g.sort_at_root)) == Some(group)
        }).collect();
    out
}

//! Shared Inspector and Hierarchy diagnostics for authored image masks.

use crate::{canvas_ops::canvas_ancestor, canvas_preview::{asset_meta, resolve_sprite_source}, state::EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_scene::{MAX_UI_MASK_DEPTH, RectTransform, UiImage, UiMask};
use me_ui_bridge::CanvasRuntime;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate { MissingImage, Unbound, Broken, ZeroSize, Singular(Entity), Depth }

impl Gate {
    pub(crate) fn tip(self) -> &'static str {
        match self {
            Self::MissingImage => "Fail-Closed · Missing same-entity UI Image",
            Self::Unbound => "Fail-Closed · No Sprite assigned",
            Self::Broken => "Fail-Closed · Sprite source or slice is missing",
            Self::ZeroSize => "Fail-Closed · Mask has zero area",
            Self::Singular(_) => "Fail-Closed · Mask transform is singular",
            Self::Depth => "Fail-Closed · Stencil depth limit exceeded",
        }
    }
}

pub(crate) struct Source {
    pub path: PathBuf,
    pub region: me_asset::SpriteRegion,
}

pub(crate) struct Status {
    pub active: bool,
    pub source: Result<Source, Gate>,
    pub gate: Option<Gate>,
    pub ancestors: Vec<Entity>,
}

pub(crate) fn source(state: &EditorState, image: Option<&UiImage>) -> Result<Source, Gate> {
    let image = image.ok_or(Gate::MissingImage)?;
    if image.sprite_guid.is_none() && image.sprite_path.is_empty() { return Err(Gate::Unbound); }
    let path = resolve_sprite_source(state, image.sprite_guid, &image.sprite_path).ok_or(Gate::Broken)?;
    let meta = asset_meta(&path).ok_or(Gate::Broken)?;
    if meta.importer != me_asset::ImporterKind::Sprite { return Err(Gate::Broken); }
    let (w, h) = image::image_dimensions(&path).map_err(|_| Gate::Broken)?;
    let region = meta.sprite.region([w, h], image.sprite_slice_id).map_err(|_| Gate::Broken)?;
    if state.missing_sprite_references.contains(&(image.sprite_guid, image.sprite_path.clone(), image.sprite_slice_id)) {
        return Err(Gate::Broken);
    }
    Ok(Source { path, region })
}

pub(crate) fn parents(app: &App, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    std::iter::successors(app.world.get::<ParentEntity>(entity).map(|p| p.0), |&entity| app.world.get::<ParentEntity>(entity).map(|p| p.0))
        .take(app.world.entities().len() as usize)
}

fn geometry(app: &App, entity: Entity) -> Option<Gate> {
    if let Some(owner) = std::iter::once(entity).chain(parents(app, entity)).find(|&e| app.world.get::<LocalTransform>(e)
        .is_some_and(|tr| tr.scale[..2].iter().any(|scale| !scale.is_finite() || scale.abs() <= f32::EPSILON))) {
        return Some(Gate::Singular(owner));
    }
    if let Some(rect) = app.world.get::<RectTransform>(entity) {
        if !rect.rotation_degrees.is_finite() || rect.anchored_position.iter().chain(&rect.size_delta).chain(&rect.anchor_min)
            .chain(&rect.anchor_max).chain(&rect.pivot).any(|v| !v.is_finite()) {
            return Some(Gate::Singular(entity));
        }
        if (0..2).any(|axis| rect.anchor_min[axis] == rect.anchor_max[axis] && rect.size_delta[axis] <= 0.0) { return Some(Gate::ZeroSize); }
    }
    let runtime = app.world.get_resource::<CanvasRuntime>();
    if let Some(node) = runtime.and_then(|r| r.frame().node(entity)) {
        if app.world.get::<RectTransform>(entity).is_some_and(|rect| rect.anchor_min != rect.anchor_max) && node.local_rect.size().min_element() <= 0.0 {
            return Some(Gate::ZeroSize);
        }
        if node.local_from_plane.is_none() { return Some(Gate::Singular(entity)); }
    }
    None
}

pub(crate) fn status(state: &EditorState, app: &App, entity: Entity, mask: UiMask) -> Status {
    let image = source(state, app.world.get::<UiImage>(entity));
    let canvas = canvas_ancestor(&app.world, entity);
    let active = mask.enabled && canvas.is_some() && EditorState::is_entity_active(app, entity);
    let mut ancestors = Vec::new();
    if active && canvas != Some(entity) {
        let mut branch = Vec::new();
        for parent in parents(app, entity) {
            branch.push(parent);
            if Some(parent) == canvas { break; }
        }
        for parent in branch.into_iter().rev().filter(|&parent| app.world.get::<UiMask>(parent).is_some_and(|mask| mask.enabled)) {
            if ancestors.len() == usize::from(MAX_UI_MASK_DEPTH) || geometry(app, parent).is_some() || source(state, app.world.get::<UiImage>(parent)).is_err() { break; }
            ancestors.push(parent);
        }
    }
    let gate = active.then(|| image.as_ref().err().copied().or_else(|| geometry(app, entity))
        .or_else(|| (ancestors.len() == usize::from(MAX_UI_MASK_DEPTH)).then_some(Gate::Depth))).flatten();
    Status { active, source: image, gate, ancestors }
}

pub(crate) fn atlas_fallback(state: &EditorState, image: Option<&UiImage>) -> Option<(me_base::AssetGuid, String)> {
    let image = image?;
    let key = me_render::sprite_assets::SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id };
    state.canvas_controls.mask_fallbacks.get(&key).cloned()
}

pub(super) fn opaque_rectangle(state: &EditorState, image: &UiImage) -> bool {
    if image.sprite_slice_id != 0 || image.draw_mode != me_base::SpriteDrawMode::Simple || image.preserve_aspect { return false; }
    let Some(path) = resolve_sprite_source(state, image.sprite_guid, &image.sprite_path) else { return false };
    let Ok(stamp) = std::fs::metadata(&path).and_then(|file| file.modified()) else { return false };
    let mut cache = state.canvas_controls.mask_opaque.borrow_mut();
    if let Some(&(_, opaque)) = cache.get(&path).filter(|(cached, _)| *cached == stamp) { return opaque; }
    let opaque = image::open(&path).is_ok_and(|image| !image.color().has_alpha() || image.into_rgba8().pixels().all(|pixel| pixel.0[3] == 255));
    cache.insert(path, (stamp, opaque));
    opaque
}

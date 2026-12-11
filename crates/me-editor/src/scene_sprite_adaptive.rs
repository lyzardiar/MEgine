use crate::{canvas_binding_ui::wrapped_label_size, kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::{SpriteDrawMode, SpriteTileMode};
use me_ecs::{Entity, Resource, bevy_ecs};
use me_render::{SpriteAdaptivePreview, SpriteGeometryReadout, SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

struct SelectedSpriteTexture(Entity, SpriteReference, SpriteTexture);

#[derive(Resource)]
struct AuthorSpriteTextures(Vec<SelectedSpriteTexture>);

fn reference(sprite: &SpriteRenderer) -> SpriteReference {
    SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id }
}

pub(crate) fn sync_textures(state: &mut EditorState, app: &mut App, mut resolve: impl FnMut(&mut EditorState, SpriteReference) -> Option<SpriteTexture>) {
    let selected = state.selected;
    let inspected = state.inspected_entity().filter(|entity| Some(*entity) != selected);
    let bindings: Vec<_> = [selected, inspected].into_iter().flatten().filter_map(|entity| {
        let sprite = app.world.get::<SpriteRenderer>(entity)?;
        if !matches!(sprite.draw_mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) { return None; }
        let reference = reference(sprite);
        if reference.is_empty() { return None; }
        let texture = resolve(state, reference.clone())?;
        Some(SelectedSpriteTexture(entity, reference, texture))
    }).collect();
    if bindings.is_empty() { app.world.remove_resource::<AuthorSpriteTextures>(); }
    else { app.world.insert_resource(AuthorSpriteTextures(bindings)); }
}

pub(crate) fn readout(app: &App, entity: Entity) -> Option<SpriteGeometryReadout> {
    let sprite = app.world.get::<SpriteRenderer>(entity)?;
    let key = reference(sprite);
    let texture = app.world.get_resource::<AuthorSpriteTextures>()?.0.iter()
        .find_map(|SelectedSpriteTexture(owner, bound, texture)| (*owner == entity && *bound == key).then_some(texture))?;
    let threshold = app.world.get_resource::<SpriteAdaptivePreview>().and_then(|preview| preview.for_entity(entity));
    Some(texture.geometry_readout(sprite, threshold))
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if !state.show_gizmos { return; }
    let Some(entity) = state.selected else { return; };
    let Some(sprite) = app.world.get::<SpriteRenderer>(entity) else { return; };
    if sprite.draw_mode != SpriteDrawMode::Tiled || sprite.tile_mode != SpriteTileMode::Adaptive || !sprite.enabled
        || state.hidden_entities.contains(&entity.to_bits()) || !EditorState::is_entity_active(app, entity) { return; }
    let Some(readout) = readout(app, entity) else { return; };
    let stack = width < 220.0;
    let status = if readout.size.contains(&0.0) { Some(("Zero size · No geometry", pk::TEXT)) }
        else if readout.tile_limit { Some(("Tile limit exceeded. Rendering as Sliced.", pk::WARN)) } else { None };
    let row = tree.spawn("scene_view::sprite_adaptive", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([8.0, (height - if stack { 62.0 } else { 44.0 }).max(0.0)]),
        overlay: true, hit_test_transparent: true, direction: if stack || status.is_some() { FlexDir::Column } else { FlexDir::Row }, width: Some((width - 16.0).max(0.0)),
        gap: if stack { 2.0 } else { 12.0 }, ..Default::default()
    });
    tree.add_child(parent, row);
    if let Some((message, color)) = status {
        wrapped_label_size(tree, row, "scene_view::sprite_adaptive_status", message, color, (width - 16.0).max(1.0), 11.0);
        return;
    }
    for ((axis, id), mode) in [("X", "scene_view::sprite_adaptive_x"), ("Y", "scene_view::sprite_adaptive_y")].into_iter().zip(readout.center_modes) {
        let label = kit::text(tree, id, &format!("{axis}: {}", mode.label()), 11.0, pk::TEXT, FontKind::SansSemibold, None);
        tree.add_child(row, label);
    }
}
